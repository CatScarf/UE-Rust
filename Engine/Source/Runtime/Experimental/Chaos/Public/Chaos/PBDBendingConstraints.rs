use ue_core::transform::FVector;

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

/// Subtract two vectors component-wise.
fn subtract(left: FVector, right: FVector) -> FVector {
    std::array::from_fn(|axis| left[axis] - right[axis])
}

/// Compute a vector magnitude.
fn magnitude(value: FVector) -> f64 {
    value[0].hypot(value[1]).hypot(value[2])
}

/// Normalize a vector when its length is positive.
fn safe_normalize(value: FVector) -> FVector {
    let length = magnitude(value);
    if length > 1e-12 {
        value.map(|component| component / length)
    } else {
        [0.; 3]
    }
}

/// Compute the dihedral bending angle between two adjacent triangles.
pub fn calc_angle(p1: FVector, p2: FVector, p3: FVector, p4: FVector) -> f64 {
    let normal1 = safe_normalize(cross(subtract(p1, p3), subtract(p2, p3)));
    let normal2 = safe_normalize(cross(subtract(p2, p4), subtract(p1, p4)));
    let shared_edge = safe_normalize(subtract(p2, p1));
    let cos_phi = dot(normal1, normal2).clamp(-1., 1.);
    let sin_phi = dot(cross(normal2, normal1), shared_edge).clamp(-1., 1.);
    sin_phi.atan2(cos_phi)
}

/// Compute the four dihedral angle gradients and the current angle.
fn calc_gradients(p1: FVector, p2: FVector, p3: FVector, p4: FVector) -> ([FVector; 4], f64) {
    let shared_edge = safe_normalize(subtract(p2, p1));
    let p13_cross_p23 = cross(subtract(p1, p3), subtract(p2, p3));
    let normal1_len = magnitude(p13_cross_p23);
    let normal1 = if normal1_len > 1e-12 {
        p13_cross_p23.map(|value| value / normal1_len)
    } else {
        [0.; 3]
    };
    let p24_cross_p14 = cross(subtract(p2, p4), subtract(p1, p4));
    let normal2_len = magnitude(p24_cross_p14);
    let normal2 = if normal2_len > 1e-12 {
        p24_cross_p14.map(|value| value / normal2_len)
    } else {
        [0.; 3]
    };
    let n2_cross_n1 = cross(normal2, normal1);
    let cos_phi = dot(normal1, normal2).clamp(-1., 1.);
    let sin_phi = dot(n2_cross_n1, shared_edge).clamp(-1., 1.);
    let grad_normal1 = if normal1_len > 1e-12 {
        let term = cross(shared_edge, normal2).map(|value| value * cos_phi);
        let term = subtract(term, normal2.map(|value| value * sin_phi));
        term.map(|value| value / normal1_len)
    } else {
        [0.; 3]
    };
    let grad_normal2 = if normal2_len > 1e-12 {
        let term = cross(normal1, shared_edge).map(|value| value * cos_phi);
        let term = subtract(term, normal1.map(|value| value * sin_phi));
        term.map(|value| value / normal2_len)
    } else {
        [0.; 3]
    };
    let d_phi_d_p13 = cross(subtract(p2, p3), grad_normal1);
    let d_phi_d_p23 = cross(grad_normal1, subtract(p1, p3));
    let d_phi_d_p24 = cross(subtract(p1, p4), grad_normal2);
    let d_phi_d_p14 = cross(grad_normal2, subtract(p2, p4));
    let p1_grad: FVector = std::array::from_fn(|axis| d_phi_d_p13[axis] + d_phi_d_p14[axis]);
    let p2_grad: FVector = std::array::from_fn(|axis| d_phi_d_p23[axis] + d_phi_d_p24[axis]);
    let p3_grad: FVector = std::array::from_fn(|axis| -d_phi_d_p13[axis] - d_phi_d_p23[axis]);
    let p4_grad: FVector = std::array::from_fn(|axis| -d_phi_d_p14[axis] - d_phi_d_p24[axis]);
    ([p1_grad, p2_grad, p3_grad, p4_grad], sin_phi.atan2(cos_phi))
}

/// Dihedral bending constraints with optional buckling stiffness switching.
#[derive(Clone, Debug)]
pub struct FPBDBendingConstraints {
    constraints: Vec<[usize; 4]>,
    rest_angles: Vec<f64>,
    is_buckled: Vec<bool>,
    particle_offset: usize,
    particle_count: usize,
    stiffness: f64,
    buckling_ratio: f64,
    buckling_stiffness: f64,
}

impl FPBDBendingConstraints {
    /// Construct bending constraints from four-particle quads and rest angles.
    pub fn new(
        constraints: Vec<[usize; 4]>,
        rest_angles: Vec<f64>,
        particle_offset: usize,
        particle_count: usize,
        stiffness: f64,
        buckling_ratio: f64,
        buckling_stiffness: f64,
    ) -> Result<Self, String> {
        if constraints.len() != rest_angles.len() {
            return Err("Bending constraints and rest angles have different lengths".into());
        }
        for (index, constraint) in constraints.iter().enumerate() {
            if constraint
                .iter()
                .any(|&particle| particle >= particle_count)
            {
                return Err(format!(
                    "Bending constraint {index} references a particle outside range"
                ));
            }
        }
        let mut result = Self {
            is_buckled: vec![false; constraints.len()],
            constraints,
            rest_angles,
            particle_offset,
            particle_count,
            stiffness: 1.,
            buckling_ratio: 0.,
            buckling_stiffness: 1.,
        };
        result.set_properties(stiffness, buckling_ratio, buckling_stiffness)?;
        Ok(result)
    }

    /// Clamp bending stiffness and buckling values into valid ranges.
    pub fn set_properties(
        &mut self,
        stiffness: f64,
        buckling_ratio: f64,
        buckling_stiffness: f64,
    ) -> Result<(), String> {
        if !stiffness.is_finite() || !buckling_ratio.is_finite() || !buckling_stiffness.is_finite()
        {
            return Err("Bending constraint properties must be finite".into());
        }
        self.stiffness = stiffness.clamp(0., 1.);
        self.buckling_ratio = buckling_ratio.clamp(0., 1.);
        self.buckling_stiffness = buckling_stiffness.clamp(0., 1.);
        Ok(())
    }

    /// Borrow the rest angles matching each constraint.
    pub fn get_rest_angles(&self) -> &[f64] {
        &self.rest_angles
    }

    /// Borrow the four-particle constraint quads.
    pub fn get_constraints(&self) -> &[[usize; 4]] {
        &self.constraints
    }

    /// Borrow the current buckling state of each constraint.
    pub fn get_is_buckled(&self) -> &[bool] {
        &self.is_buckled
    }

    /// Recompute rest angles from the supplied reference positions.
    pub fn reset_rest_angles(&mut self, positions: &[FVector]) -> Result<(), String> {
        if positions.len() < self.particle_count {
            return Err("Bending reference positions are too short".into());
        }
        for (index, constraint) in self.constraints.iter().enumerate() {
            let p1 = positions[constraint[0] + self.particle_offset];
            let p2 = positions[constraint[1] + self.particle_offset];
            let p3 = positions[constraint[2] + self.particle_offset];
            let p4 = positions[constraint[3] + self.particle_offset];
            self.rest_angles[index] = calc_angle(p1, p2, p3, p4);
        }
        Ok(())
    }

    /// Apply bending projections to the supplied cloth positions.
    pub fn apply_constraints(
        &mut self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        _dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if positions.len() < self.particle_count
            || inverse_masses.len() < self.particle_count
            || iterations == 0
        {
            return Err("Bending constraint arrays are too small or have no iterations".into());
        }
        for _ in 0..iterations {
            for (constraint_index, constraint) in self.constraints.iter().enumerate() {
                let indices: [usize; 4] =
                    std::array::from_fn(|i| constraint[i] + self.particle_offset);
                if indices.iter().any(|&index| index >= positions.len()) {
                    return Err("Bending constraint particle index is out of range".into());
                }
                let p1 = positions[indices[0]];
                let p2 = positions[indices[1]];
                let p3 = positions[indices[2]];
                let p4 = positions[indices[3]];
                let (gradients, angle) = calc_gradients(p1, p2, p3, p4);
                let rest_angle = self.rest_angles[constraint_index];
                let buckled = std::f64::consts::PI - angle.abs()
                    < self.buckling_ratio * (std::f64::consts::PI - rest_angle.abs());
                self.is_buckled[constraint_index] = buckled;
                let stiffness = if buckled {
                    self.buckling_stiffness
                } else {
                    self.stiffness
                };
                let denominator: f64 = indices
                    .iter()
                    .zip(gradients.iter())
                    .map(|(&index, gradient)| {
                        inverse_masses[index].max(0.) * dot(*gradient, *gradient)
                    })
                    .sum();
                if denominator <= 1e-18 {
                    continue;
                }
                let limit = std::f64::consts::PI * 0.25;
                let delta = (stiffness * (angle - rest_angle)).clamp(-limit, limit);
                let scale = delta / denominator;
                for (slot, &index) in indices.iter().enumerate() {
                    let Some(position) = positions.get_mut(index) else {
                        continue;
                    };
                    let weight = inverse_masses[index].max(0.) * scale;
                    for axis in 0..3 {
                        position[axis] -= gradients[slot][axis] * weight;
                    }
                }
            }
        }
        Ok(())
    }
}

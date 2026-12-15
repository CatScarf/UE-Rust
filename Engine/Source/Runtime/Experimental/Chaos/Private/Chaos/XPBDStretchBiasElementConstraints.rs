use ue_core::transform::FVector;

/// Compute a vector magnitude.
fn magnitude(value: FVector) -> f64 {
    value[0].hypot(value[1]).hypot(value[2])
}

/// Stretch and bias XPBD element constraints over cloth triangles.
#[derive(Clone, Debug)]
pub struct FXPBDStretchBiasElementConstraints {
    constraints: Vec<[usize; 3]>,
    rest_stretch_lengths: Vec<FVector>,
    particle_offset: usize,
    particle_count: usize,
    stiffness_warp: f64,
    stiffness_weft: f64,
    stiffness_bias: f64,
    damping_ratio: f64,
    warp_scale: f64,
    weft_scale: f64,
}

impl FXPBDStretchBiasElementConstraints {
    /// Construct stretch bias constraints from local triangle elements and rest edge lengths.
    pub fn new(
        particle_offset: usize,
        particle_count: usize,
        constraints: Vec<[usize; 3]>,
        rest_stretch_lengths: Vec<FVector>,
    ) -> Result<Self, String> {
        if constraints.len() != rest_stretch_lengths.len() {
            return Err("Stretch bias constraints and rest lengths differ in length".into());
        }
        for constraint in &constraints {
            if constraint.iter().any(|&index| index >= particle_count) {
                return Err("Stretch bias constraint references a particle outside range".into());
            }
        }
        if rest_stretch_lengths
            .iter()
            .any(|rest| rest.iter().any(|value| !value.is_finite() || *value < 0.))
        {
            return Err("Stretch bias rest lengths must be finite and non-negative".into());
        }
        Ok(Self {
            constraints,
            rest_stretch_lengths,
            particle_offset,
            particle_count,
            stiffness_warp: 1.,
            stiffness_weft: 1.,
            stiffness_bias: 1.,
            damping_ratio: 0.,
            warp_scale: 1.,
            weft_scale: 1.,
        })
    }

    /// Replace the warp, weft and bias stiffness and damping properties.
    pub fn set_properties(
        &mut self,
        stiffness_warp: f64,
        stiffness_weft: f64,
        stiffness_bias: f64,
        damping_ratio: f64,
        warp_scale: f64,
        weft_scale: f64,
    ) -> Result<(), String> {
        let values = [
            stiffness_warp,
            stiffness_weft,
            stiffness_bias,
            damping_ratio,
            warp_scale,
            weft_scale,
        ];
        if values.iter().any(|value| !value.is_finite()) {
            return Err("Stretch bias properties must be finite".into());
        }
        self.stiffness_warp = stiffness_warp.clamp(1e-4, 1e7);
        self.stiffness_weft = stiffness_weft.clamp(1e-4, 1e7);
        self.stiffness_bias = stiffness_bias.clamp(1e-4, 1e7);
        self.damping_ratio = damping_ratio.clamp(0., 1000.);
        self.warp_scale = warp_scale.clamp(0., 1e7);
        self.weft_scale = weft_scale.clamp(0., 1e7);
        Ok(())
    }

    /// Borrow the triangle element constraints.
    pub fn get_constraints(&self) -> &[[usize; 3]] {
        &self.constraints
    }

    /// Borrow the rest edge lengths for each triangle.
    pub fn get_rest_stretch_lengths(&self) -> &[FVector] {
        &self.rest_stretch_lengths
    }

    /// Return the warp and weft scale factors.
    pub fn get_warp_weft_scale(&self) -> (f64, f64) {
        (self.warp_scale, self.weft_scale)
    }

    /// Return the configured damping ratio.
    pub fn get_damping_ratio(&self) -> f64 {
        self.damping_ratio
    }

    /// Update rest edge lengths for the stored constraints.
    pub fn reset_rest_lengths(&mut self, positions: &[FVector]) -> Result<(), String> {
        if positions.len() < self.particle_offset + self.particle_count {
            return Err("Stretch bias positions are too short".into());
        }
        for (index, constraint) in self.constraints.iter().enumerate() {
            let p0 = positions[constraint[0] + self.particle_offset];
            let p1 = positions[constraint[1] + self.particle_offset];
            let p2 = positions[constraint[2] + self.particle_offset];
            let edge01: FVector = std::array::from_fn(|axis| p1[axis] - p0[axis]);
            let edge12: FVector = std::array::from_fn(|axis| p2[axis] - p1[axis]);
            let edge20: FVector = std::array::from_fn(|axis| p0[axis] - p2[axis]);
            self.rest_stretch_lengths[index] =
                [magnitude(edge01), magnitude(edge12), magnitude(edge20)];
        }
        Ok(())
    }

    /// Apply stretch and bias edge projections to the cloth positions.
    pub fn apply(
        &self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid stretch bias time step {dt}"));
        }
        if positions.len() < self.particle_offset + self.particle_count
            || inverse_masses.len() < self.particle_offset + self.particle_count
        {
            return Err("Stretch bias particle arrays are too small".into());
        }
        if iterations == 0 {
            return Ok(());
        }
        let stiffnesses = [
            self.stiffness_warp.clamp(0., 1.),
            self.stiffness_weft.clamp(0., 1.),
            self.stiffness_bias.clamp(0., 1.),
        ];
        for _ in 0..iterations {
            for (constraint_index, constraint) in self.constraints.iter().enumerate() {
                let rest = self.rest_stretch_lengths[constraint_index];
                let edges = [
                    (constraint[0], constraint[1], rest[0]),
                    (constraint[1], constraint[2], rest[1]),
                    (constraint[2], constraint[0], rest[2]),
                ];
                for (edge_index, (start, end, rest_length)) in edges.into_iter().enumerate() {
                    let start = start + self.particle_offset;
                    let end = end + self.particle_offset;
                    let delta: FVector =
                        std::array::from_fn(|axis| positions[end][axis] - positions[start][axis]);
                    let length = magnitude(delta);
                    if length <= 1e-12 {
                        continue;
                    }
                    let direction = delta.map(|value| value / length);
                    let weight_start = inverse_masses[start].max(0.);
                    let weight_end = inverse_masses[end].max(0.);
                    let denominator = weight_start + weight_end;
                    if denominator <= 1e-12 {
                        continue;
                    }
                    let error = length - rest_length;
                    let stiffness = stiffnesses[edge_index.min(2)];
                    let scale = error * stiffness / denominator;
                    for axis in 0..3 {
                        positions[start][axis] += direction[axis] * scale * weight_start;
                        positions[end][axis] -= direction[axis] * scale * weight_end;
                    }
                }
            }
        }
        Ok(())
    }
}

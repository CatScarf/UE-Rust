use ue_core::transform::FVector;

/// Axial spring constraints between a vertex and a barycentric edge point.
#[derive(Clone, Debug)]
pub struct FPBDAxialSpringConstraints {
    constraints: Vec<[usize; 3]>,
    barys: Vec<f64>,
    dists: Vec<f64>,
    particle_offset: usize,
    particle_count: usize,
    stiffness: f64,
}

impl FPBDAxialSpringConstraints {
    /// Construct axial springs from local triangle constraints and barycentric weights.
    pub fn new(
        particle_offset: usize,
        particle_count: usize,
        constraints: Vec<[usize; 3]>,
        barys: Vec<f64>,
    ) -> Result<Self, String> {
        if constraints.len() != barys.len() {
            return Err("Axial spring constraints and barycentric weights differ".into());
        }
        for constraint in &constraints {
            if constraint.iter().any(|&index| index >= particle_count) {
                return Err("Axial spring constraint references a particle outside range".into());
            }
        }
        if barys
            .iter()
            .any(|value| !value.is_finite() || !(0. ..=1.).contains(value))
        {
            return Err("Axial spring barycentric weights must be in [0, 1]".into());
        }
        let count = constraints.len();
        Ok(Self {
            constraints,
            barys,
            dists: vec![0.; count],
            particle_offset,
            particle_count,
            stiffness: 1.,
        })
    }

    /// Replace the axial spring stiffness fraction.
    pub fn set_properties(&mut self, stiffness: f64) -> Result<(), String> {
        if !stiffness.is_finite() || stiffness < 0. {
            return Err(format!("Invalid axial spring stiffness {stiffness}"));
        }
        self.stiffness = stiffness.clamp(0., 1.);
        Ok(())
    }

    /// Return the axial spring stiffness fraction.
    pub fn get_stiffness(&self) -> f64 {
        self.stiffness
    }

    /// Borrow the triangle constraints.
    pub fn get_constraints(&self) -> &[[usize; 3]] {
        &self.constraints
    }

    /// Borrow the barycentric edge weights.
    pub fn get_barys(&self) -> &[f64] {
        &self.barys
    }

    /// Borrow the rest distances.
    pub fn get_dists(&self) -> &[f64] {
        &self.dists
    }

    /// Compute one axial rest distance from three points and a barycentric weight.
    fn compute_distance(vertex: FVector, edge0: FVector, edge1: FVector, bary: f64) -> f64 {
        let edge_point: FVector =
            std::array::from_fn(|axis| edge0[axis] * (1. - bary) + edge1[axis] * bary);
        let delta: FVector = std::array::from_fn(|axis| vertex[axis] - edge_point[axis]);
        delta[0].hypot(delta[1]).hypot(delta[2])
    }

    /// Recompute all rest distances from the supplied reference positions.
    pub fn reset_rest_lengths(&mut self, positions: &[FVector]) -> Result<(), String> {
        if positions.len() < self.particle_offset + self.particle_count {
            return Err("Axial spring positions are too small".into());
        }
        for (index, constraint) in self.constraints.iter().enumerate() {
            let vertex = positions[constraint[0] + self.particle_offset];
            let edge0 = positions[constraint[1] + self.particle_offset];
            let edge1 = positions[constraint[2] + self.particle_offset];
            self.dists[index] = Self::compute_distance(vertex, edge0, edge1, self.barys[index]);
        }
        Ok(())
    }

    /// Apply axial spring projections to the cloth positions.
    pub fn apply(
        &self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid axial spring time step {dt}"));
        }
        if positions.len() < self.particle_offset + self.particle_count
            || inverse_masses.len() < self.particle_offset + self.particle_count
        {
            return Err("Axial spring particle arrays are too small".into());
        }
        for _ in 0..iterations {
            for (index, constraint) in self.constraints.iter().enumerate() {
                let vertex = constraint[0] + self.particle_offset;
                let edge0 = constraint[1] + self.particle_offset;
                let edge1 = constraint[2] + self.particle_offset;
                let bary = self.barys[index];
                let edge_point: FVector = std::array::from_fn(|axis| {
                    positions[edge0][axis] * (1. - bary) + positions[edge1][axis] * bary
                });
                let delta: FVector =
                    std::array::from_fn(|axis| positions[vertex][axis] - edge_point[axis]);
                let length = delta[0].hypot(delta[1]).hypot(delta[2]);
                if length <= 1e-12 {
                    continue;
                }
                let direction = delta.map(|value| value / length);
                let weight_vertex = inverse_masses[vertex].max(0.);
                let weight_edge0 = inverse_masses[edge0].max(0.);
                let weight_edge1 = inverse_masses[edge1].max(0.);
                let denominator = weight_vertex
                    + weight_edge0 * (1. - bary) * (1. - bary)
                    + weight_edge1 * bary * bary;
                if denominator <= 1e-12 {
                    continue;
                }
                let error = length - self.dists[index];
                let scale = error * self.stiffness / denominator;
                for axis in 0..3 {
                    positions[vertex][axis] -= direction[axis] * scale * weight_vertex;
                    positions[edge0][axis] += direction[axis] * scale * (1. - bary) * weight_edge0;
                    positions[edge1][axis] += direction[axis] * scale * bary * weight_edge1;
                }
            }
        }
        Ok(())
    }
}

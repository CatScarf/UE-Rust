#[path = "Deformable/ChaosDeformableSolver.rs"]
pub mod chaos_deformable_solver;
#[path = "NeohookeanModel.rs"]
pub mod neohookean_model;
#[path = "PBDTriangleMeshIntersections.rs"]
pub mod pbd_triangle_mesh_intersections;
use ue_core::transform::FVector;

use crate::pbd_bending_constraints::FPBDBendingConstraints;
use crate::pbd_long_range_constraints::FPBDLongRangeConstraints;

/// Compute a vector magnitude.
fn magnitude(value: FVector) -> f64 {
    value[0].hypot(value[1]).hypot(value[2])
}

/// Distance constraint between two cloth particles.
#[derive(Clone, Copy, Debug)]
pub struct FEdgeConstraint {
    pub start_index: usize,
    pub end_index: usize,
    pub rest_length: f64,
    pub stiffness: f64,
}

/// XPBD cloth evolution with distance, long-range tether and bending constraints.
#[derive(Clone, Debug)]
pub struct FPBDEvolution {
    positions: Vec<FVector>,
    velocities: Vec<FVector>,
    previous_positions: Vec<FVector>,
    inverse_masses: Vec<f64>,
    edges: Vec<FEdgeConstraint>,
    long_range: Option<FPBDLongRangeConstraints>,
    bending: Option<FPBDBendingConstraints>,
    gravity: FVector,
    iterations: usize,
}

impl FPBDEvolution {
    /// Construct an evolution with gravity and a positive XPBD iteration count.
    pub fn new(gravity: FVector, iterations: usize) -> Result<Self, String> {
        if !gravity.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid cloth gravity {gravity:?}"));
        }
        if iterations == 0 {
            return Err("Cloth iterations must be positive".into());
        }
        Ok(Self {
            positions: Vec::new(),
            velocities: Vec::new(),
            previous_positions: Vec::new(),
            inverse_masses: Vec::new(),
            edges: Vec::new(),
            long_range: None,
            bending: None,
            gravity,
            iterations,
        })
    }

    /// Append one cloth particle with its inverse mass and return its index.
    pub fn add_particle(&mut self, position: FVector, inverse_mass: f64) -> Result<usize, String> {
        if !position.iter().all(|value| value.is_finite())
            || !inverse_mass.is_finite()
            || inverse_mass < 0.
        {
            return Err(format!(
                "Invalid cloth particle position {position:?} or inverse mass {inverse_mass}"
            ));
        }
        self.positions.push(position);
        self.velocities.push([0.; 3]);
        self.previous_positions.push(position);
        self.inverse_masses.push(inverse_mass);
        Ok(self.positions.len() - 1)
    }

    /// Add one XPBD distance constraint between two existing particles.
    pub fn add_edge_constraint(
        &mut self,
        start_index: usize,
        end_index: usize,
        rest_length: f64,
        stiffness: f64,
    ) -> Result<(), String> {
        if start_index >= self.positions.len() || end_index >= self.positions.len() {
            return Err("Cloth edge constraint references a missing particle".into());
        }
        if !rest_length.is_finite() || rest_length < 0. || !stiffness.is_finite() {
            return Err("Cloth edge constraint has invalid properties".into());
        }
        self.edges.push(FEdgeConstraint {
            start_index,
            end_index,
            rest_length,
            stiffness: stiffness.clamp(0., 1.),
        });
        Ok(())
    }

    /// Attach optional long-range tether constraints.
    pub fn set_long_range(&mut self, constraints: FPBDLongRangeConstraints) {
        self.long_range = Some(constraints);
    }

    /// Attach optional bending constraints.
    pub fn set_bending(&mut self, constraints: FPBDBendingConstraints) {
        self.bending = Some(constraints);
    }

    /// Borrow the cloth particle positions.
    pub fn positions(&self) -> &[FVector] {
        &self.positions
    }

    /// Borrow the cloth particle velocities.
    pub fn velocities(&self) -> &[FVector] {
        &self.velocities
    }

    /// Borrow the cloth particle inverse masses.
    pub fn inverse_masses(&self) -> &[f64] {
        &self.inverse_masses
    }

    /// Advance cloth simulation by one time step.
    pub fn step(&mut self, dt: f64) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid cloth time step {dt}"));
        }
        for index in 0..self.positions.len() {
            let dynamic = self.inverse_masses[index] > 0.;
            if dynamic {
                for axis in 0..3 {
                    self.velocities[index][axis] += self.gravity[axis] * dt;
                }
            }
            self.previous_positions[index] = self.positions[index];
            if dynamic {
                for axis in 0..3 {
                    self.positions[index][axis] += self.velocities[index][axis] * dt;
                }
            }
        }
        for _ in 0..self.iterations {
            self.solve_edges()?;
            if let Some(long_range) = &self.long_range {
                long_range
                    .apply_constraints(&mut self.positions, &self.inverse_masses, dt, 1)
                    .map_err(|error| format!("Long-range cloth solve failed: {error}"))?;
            }
            if let Some(bending) = &mut self.bending {
                bending
                    .apply_constraints(&mut self.positions, &self.inverse_masses, dt, 1)
                    .map_err(|error| format!("Bending cloth solve failed: {error}"))?;
            }
        }
        for index in 0..self.positions.len() {
            for axis in 0..3 {
                let velocity =
                    (self.positions[index][axis] - self.previous_positions[index][axis]) / dt;
                if !velocity.is_finite() || !self.positions[index][axis].is_finite() {
                    return Err("Cloth integration produced non-finite state".into());
                }
                self.velocities[index][axis] = velocity;
            }
        }
        Ok(())
    }

    /// Project all cloth edge distance constraints once.
    fn solve_edges(&mut self) -> Result<(), String> {
        for edge in &self.edges {
            let Some(&start_position) = self.positions.get(edge.start_index) else {
                return Err("Cloth edge start index is out of range".into());
            };
            let Some(&end_position) = self.positions.get(edge.end_index) else {
                return Err("Cloth edge end index is out of range".into());
            };
            let delta: FVector =
                std::array::from_fn(|axis| end_position[axis] - start_position[axis]);
            let length = magnitude(delta);
            if !length.is_finite() || length <= 1e-12 {
                continue;
            }
            let direction = delta.map(|value| value / length);
            let error = length - edge.rest_length;
            let weight_start = self.inverse_masses[edge.start_index].max(0.);
            let weight_end = self.inverse_masses[edge.end_index].max(0.);
            let denominator = weight_start + weight_end;
            if denominator <= 1e-12 {
                continue;
            }
            let scale = edge.stiffness * error / denominator;
            for axis in 0..3 {
                self.positions[edge.start_index][axis] += direction[axis] * scale * weight_start;
                self.positions[edge.end_index][axis] -= direction[axis] * scale * weight_end;
            }
        }
        Ok(())
    }
}

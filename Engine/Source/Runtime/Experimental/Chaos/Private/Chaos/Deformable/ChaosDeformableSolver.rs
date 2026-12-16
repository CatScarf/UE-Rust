//! Unified XPBD tetrahedral Neo-Hookean and cloth deformable solver matching UE 6 `FDeformableSolver`.

use ue_core::transform::FVector;

use crate::pbd_evolution::neohookean_model::{FNeohookeanTetrahedron, lame_from_youngs_poisson};
use crate::pbd_evolution::pbd_triangle_mesh_intersections::{
    FPBDTriangleMeshIntersections, detect_contour_intersections,
};

const SMALL_NUMBER: f64 = 1e-10;

/// Add two 3D vectors component-wise.
fn add(a: FVector, b: FVector) -> FVector {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Subtract two 3D vectors component-wise.
fn sub(a: FVector, b: FVector) -> FVector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Scale a 3D vector by a scalar.
fn scale(v: FVector, s: f64) -> FVector {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// Euclidean length of a 3D vector.
fn length(v: FVector) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Configuration properties matching UE 6 `FDeformableSolverProperties`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FDeformableSolverProperties {
    pub num_solver_substeps: usize,
    pub num_solver_iterations: usize,
    pub gravity: FVector,
    pub damping: f64,
    pub enable_self_intersections: bool,
    pub enable_floor_collision: bool,
    pub floor_z: f64,
    pub floor_friction: f64,
    pub contour_minimization_post_steps: usize,
}

impl Default for FDeformableSolverProperties {
    /// Build default deformable solver settings with UE 6 Z-up gravity.
    fn default() -> Self {
        Self {
            num_solver_substeps: 2,
            num_solver_iterations: 8,
            gravity: [0.0, 0.0, -980.0],
            damping: 0.02,
            enable_self_intersections: false,
            enable_floor_collision: true,
            floor_z: 0.0,
            floor_friction: 0.3,
            contour_minimization_post_steps: 2,
        }
    }
}

/// XPBD distance-spring constraint connecting two deformable particles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FDeformableSpringConstraint {
    pub p0: usize,
    pub p1: usize,
    pub rest_length: f64,
    pub compliance: f64,
}

/// Kinematic pin constraint driving one particle toward a target world position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FKinematicPinConstraint {
    pub particle_index: usize,
    pub target_position: FVector,
    pub stiffness: f64,
}

/// Step telemetry produced by `FDeformableSolver::advance_dt`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FDeformableStepStats {
    pub frame: u64,
    pub time: f64,
    pub total_tet_strain_energy: f64,
    pub floor_contacts: usize,
    pub resolved_intersections: usize,
}

/// Deformable FEM + cloth physics solver matching UE 6 `Chaos::Softs::FDeformableSolver`.
#[derive(Clone, Debug)]
pub struct FDeformableSolver {
    pub properties: FDeformableSolverProperties,
    pub positions: Vec<FVector>,
    pub predicted: Vec<FVector>,
    pub velocities: Vec<FVector>,
    pub inv_masses: Vec<f64>,
    pub tetrahedra: Vec<FNeohookeanTetrahedron>,
    pub springs: Vec<FDeformableSpringConstraint>,
    pub surface_triangles: Vec<[usize; 3]>,
    pub kinematic_pins: Vec<FKinematicPinConstraint>,
    pub enabled: bool,
    pub frame: u64,
    pub time: f64,
    pub last_stats: FDeformableStepStats,
}

impl FDeformableSolver {
    /// Construct an empty deformable solver with the supplied configuration.
    pub fn new(properties: FDeformableSolverProperties) -> Self {
        Self {
            properties,
            positions: Vec::new(),
            predicted: Vec::new(),
            velocities: Vec::new(),
            inv_masses: Vec::new(),
            tetrahedra: Vec::new(),
            springs: Vec::new(),
            surface_triangles: Vec::new(),
            kinematic_pins: Vec::new(),
            enabled: true,
            frame: 0,
            time: 0.0,
            last_stats: FDeformableStepStats::default(),
        }
    }

    /// Add one deformable particle (`mass <= 0` creates a fixed/kinematic particle).
    pub fn add_particle(&mut self, position: FVector, mass: f64) -> usize {
        let idx = self.positions.len();
        self.positions.push(position);
        self.predicted.push(position);
        self.velocities.push([0.0; 3]);
        self.inv_masses
            .push(if mass > SMALL_NUMBER { 1.0 / mass } else { 0.0 });
        idx
    }

    /// Add a Neo-Hookean tetrahedral FEM element using Young's modulus and Poisson ratio.
    pub fn add_tetrahedron(
        &mut self,
        indices: [usize; 4],
        youngs_modulus: f64,
        poisson_ratio: f64,
    ) -> Result<usize, String> {
        let (mu, lambda) = lame_from_youngs_poisson(youngs_modulus, poisson_ratio)?;
        let rest_x = [
            *self
                .positions
                .get(indices[0])
                .ok_or("Tet vertex 0 out of range")?,
            *self
                .positions
                .get(indices[1])
                .ok_or("Tet vertex 1 out of range")?,
            *self
                .positions
                .get(indices[2])
                .ok_or("Tet vertex 2 out of range")?,
            *self
                .positions
                .get(indices[3])
                .ok_or("Tet vertex 3 out of range")?,
        ];
        let tet = FNeohookeanTetrahedron::from_rest_positions(indices, rest_x, mu, lambda)?;
        self.tetrahedra.push(tet);
        Ok(self.tetrahedra.len() - 1)
    }

    /// Add a structural XPBD distance spring initialized from current particle rest distance.
    pub fn add_spring(&mut self, p0: usize, p1: usize, compliance: f64) -> Result<usize, String> {
        let x0 = *self.positions.get(p0).ok_or("Spring p0 out of range")?;
        let x1 = *self.positions.get(p1).ok_or("Spring p1 out of range")?;
        let rest_length = length(sub(x1, x0));
        self.springs.push(FDeformableSpringConstraint {
            p0,
            p1,
            rest_length,
            compliance: compliance.max(0.0),
        });
        Ok(self.springs.len() - 1)
    }

    /// Add a soft or rigid kinematic pin target on a particle.
    pub fn add_kinematic_pin(
        &mut self,
        particle_index: usize,
        target_position: FVector,
        stiffness: f64,
    ) -> Result<(), String> {
        if particle_index >= self.positions.len() {
            return Err("Kinematic pin particle index out of range".into());
        }
        self.kinematic_pins.push(FKinematicPinConstraint {
            particle_index,
            target_position,
            stiffness: stiffness.clamp(0.0, 1.0),
        });
        Ok(())
    }

    /// Compute total Neo-Hookean elastic potential energy across all tetrahedral elements.
    pub fn total_strain_energy(&self) -> f64 {
        let mut energy = 0.0;
        for tet in &self.tetrahedra {
            let x = [
                self.positions[tet.indices[0]],
                self.positions[tet.indices[1]],
                self.positions[tet.indices[2]],
                self.positions[tet.indices[3]],
            ];
            energy += tet.strain_energy(x);
        }
        energy
    }

    /// Advance the deformable simulation by `delta_time` using XPBD substeps.
    pub fn advance_dt(&mut self, delta_time: f64) -> Result<(), String> {
        if !self.enabled || delta_time <= 0.0 {
            return Ok(());
        }
        if !delta_time.is_finite() {
            return Err(format!("Invalid deformable delta_time {delta_time}"));
        }
        let substeps = self.properties.num_solver_substeps.max(1);
        let iters = self.properties.num_solver_iterations.max(1);
        let sub_dt = delta_time / (substeps as f64);
        let mut total_floor_contacts = 0usize;
        let mut total_intersections = 0usize;

        for _ in 0..substeps {
            let damp = (1.0 - self.properties.damping * sub_dt).clamp(0.0, 1.0);
            for idx in 0..self.positions.len() {
                if self.inv_masses[idx] > 0.0 {
                    let v = scale(
                        add(self.velocities[idx], scale(self.properties.gravity, sub_dt)),
                        damp,
                    );
                    self.velocities[idx] = v;
                    self.predicted[idx] = add(self.positions[idx], scale(v, sub_dt));
                } else {
                    self.predicted[idx] = self.positions[idx];
                }
            }

            let mut lambdas_h = vec![0.0; self.tetrahedra.len()];
            let mut lambdas_d = vec![0.0; self.tetrahedra.len()];
            let mut lambdas_s = vec![0.0; self.springs.len()];

            for _ in 0..iters {
                for (t_idx, tet) in self.tetrahedra.iter().enumerate() {
                    tet.project_xpbd(
                        &mut self.predicted,
                        &self.inv_masses,
                        sub_dt,
                        &mut lambdas_h[t_idx],
                        &mut lambdas_d[t_idx],
                    )?;
                }
                for (s_idx, spring) in self.springs.iter().enumerate() {
                    project_xpbd_spring(
                        &mut self.predicted,
                        &self.inv_masses,
                        spring,
                        sub_dt,
                        &mut lambdas_s[s_idx],
                    );
                }
                for pin in &self.kinematic_pins {
                    if self.inv_masses[pin.particle_index] > 0.0 {
                        let cur = self.predicted[pin.particle_index];
                        self.predicted[pin.particle_index] =
                            add(cur, scale(sub(pin.target_position, cur), pin.stiffness));
                    }
                }
                if self.properties.enable_floor_collision {
                    total_floor_contacts += self.project_floor_contacts();
                }
            }

            let inv_dt = 1.0 / sub_dt;
            for idx in 0..self.positions.len() {
                if self.inv_masses[idx] > 0.0 {
                    self.velocities[idx] =
                        scale(sub(self.predicted[idx], self.positions[idx]), inv_dt);
                    self.positions[idx] = self.predicted[idx];
                }
            }

            if self.properties.enable_self_intersections && !self.surface_triangles.is_empty() {
                let resolver = FPBDTriangleMeshIntersections::new(0, self.positions.len());
                for _ in 0..self.properties.contour_minimization_post_steps {
                    let hits =
                        detect_contour_intersections(&self.positions, &self.surface_triangles);
                    if hits.is_empty() {
                        break;
                    }
                    total_intersections += hits.len();
                    resolver.apply(&mut self.positions, &self.inv_masses, &hits);
                }
            }
        }

        self.frame += 1;
        self.time += delta_time;
        self.last_stats = FDeformableStepStats {
            frame: self.frame,
            time: self.time,
            total_tet_strain_energy: self.total_strain_energy(),
            floor_contacts: total_floor_contacts,
            resolved_intersections: total_intersections,
        };
        Ok(())
    }

    /// Enforce half-space floor contact and Coulomb tangential friction on predicted positions.
    fn project_floor_contacts(&mut self) -> usize {
        let floor_z = self.properties.floor_z;
        let friction = self.properties.floor_friction.clamp(0.0, 1.0);
        let mut count = 0usize;
        for idx in 0..self.predicted.len() {
            if self.inv_masses[idx] <= 0.0 {
                continue;
            }
            if self.predicted[idx][2] < floor_z {
                let pen = floor_z - self.predicted[idx][2];
                self.predicted[idx][2] = floor_z;
                let dx = self.predicted[idx][0] - self.positions[idx][0];
                let dy = self.predicted[idx][1] - self.positions[idx][1];
                let slip = dx.hypot(dy);
                if slip > SMALL_NUMBER && friction > 0.0 {
                    let max_damp = (friction * pen).min(slip);
                    let scale_xy = (slip - max_damp) / slip;
                    self.predicted[idx][0] = self.positions[idx][0] + dx * scale_xy;
                    self.predicted[idx][1] = self.positions[idx][1] + dy * scale_xy;
                }
                count += 1;
            }
        }
        count
    }
}

/// Apply one XPBD distance-spring projection step.
fn project_xpbd_spring(
    predicted: &mut [FVector],
    inv_masses: &[f64],
    spring: &FDeformableSpringConstraint,
    dt: f64,
    lambda_acc: &mut f64,
) {
    let w0 = inv_masses[spring.p0];
    let w1 = inv_masses[spring.p1];
    let w_sum = w0 + w1;
    if w_sum <= SMALL_NUMBER {
        return;
    }
    let delta = sub(predicted[spring.p1], predicted[spring.p0]);
    let dist = length(delta);
    if dist <= SMALL_NUMBER {
        return;
    }
    let c = dist - spring.rest_length;
    let alpha = spring.compliance / (dt * dt);
    let dl = -(c + alpha * *lambda_acc) / (w_sum + alpha);
    *lambda_acc += dl;
    let dir = scale(delta, 1.0 / dist);
    if w0 > 0.0 {
        predicted[spring.p0] = sub(predicted[spring.p0], scale(dir, w0 * dl));
    }
    if w1 > 0.0 {
        predicted[spring.p1] = add(predicted[spring.p1], scale(dir, w1 * dl));
    }
}

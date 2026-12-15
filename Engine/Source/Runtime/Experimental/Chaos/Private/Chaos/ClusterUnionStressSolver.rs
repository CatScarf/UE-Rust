use ue_core::transform::FVector;

use crate::defines::FChaosPhysicsMaterialStrength;

/// Cross product of two vectors.
fn cross(left: FVector, right: FVector) -> FVector {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

/// Dot product of two vectors.
fn dot(left: FVector, right: FVector) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// Compute a vector magnitude.
fn magnitude(value: FVector) -> f64 {
    value[0].hypot(value[1]).hypot(value[2])
}

/// Evaluate the compression, tensile and shear stress ratios of one connection.
fn evaluate_connection_stress(
    strength: &FChaosPhysicsMaterialStrength,
    strength_scalar: f32,
    mass: f64,
    center_of_mass: FVector,
    connection_area: f32,
    connection_center: FVector,
    connection_normal: FVector,
) -> FConnectionEvalResult {
    if connection_area < 1e-5 || mass < 1e-5 || strength_scalar <= 0. {
        return FConnectionEvalResult::default();
    }
    let area = connection_area as f64;
    let radius = (area.abs() / std::f64::consts::PI).sqrt();
    let radius_power4 = radius * radius * radius * radius;
    let area_moment = radius_power4 * std::f64::consts::PI / 4.;
    let polar_moment = radius_power4 * std::f64::consts::PI / 2.;
    let one_over_area = 1. / area;
    let gravity_force: FVector = [0., 0., -981. * mass];
    let lever: FVector = std::array::from_fn(|axis| center_of_mass[axis] - connection_center[axis]);
    let sum_moments = cross(lever, gravity_force);
    let tension_linear = dot(gravity_force, connection_normal);
    let tension_linear_stress = tension_linear * one_over_area;
    let normal_force: FVector =
        std::array::from_fn(|axis| connection_normal[axis] * tension_linear);
    let shear_force: FVector = std::array::from_fn(|axis| gravity_force[axis] - normal_force[axis]);
    let shear_linear_stress = magnitude(shear_force) * one_over_area;
    let torsion_moment = dot(sum_moments, connection_normal);
    let shear_stress_torsion = torsion_moment.abs() * radius / polar_moment;
    let flexion_vector: FVector =
        std::array::from_fn(|axis| sum_moments[axis] - torsion_moment * connection_normal[axis]);
    let tension_stress_flexion = magnitude(flexion_vector) * radius / area_moment;
    let tensile_stress = tension_linear_stress + tension_stress_flexion;
    let _shear_stress = shear_linear_stress + shear_stress_torsion;
    let compression_stress = -tensile_stress;
    let scalar = strength_scalar as f64;
    FConnectionEvalResult {
        compression_stress_ratio: (compression_stress
            / (strength.compression_strength as f64 * scalar))
            as f32,
        tensile_stress_ratio: (tensile_stress / (strength.tensile_strength as f64 * scalar)) as f32,
        shear_stress_ratio: (tensile_stress / (strength.shear_strength as f64 * scalar)) as f32,
    }
}

/// Stress ratios computed for one connection.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FConnectionEvalResult {
    pub compression_stress_ratio: f32,
    pub tensile_stress_ratio: f32,
    pub shear_stress_ratio: f32,
}

impl FConnectionEvalResult {
    /// Return the largest of the three stress ratios.
    pub fn get_max_stress_ratio(&self) -> f32 {
        self.compression_stress_ratio
            .max(self.tensile_stress_ratio)
            .max(self.shear_stress_ratio)
    }

    /// Report whether any stress ratio reached failure.
    pub fn has_failed(&self) -> bool {
        self.compression_stress_ratio >= 1.
            || self.tensile_stress_ratio >= 1.
            || self.shear_stress_ratio >= 1.
    }

    /// Report whether the largest stress ratio exceeds a threshold.
    pub fn is_greater_than(&self, stress_ratio: f32) -> bool {
        self.get_max_stress_ratio() > stress_ratio
    }
}

/// Failed connection found during the stress solve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNodeEvalResult {
    pub node_a: usize,
    pub node_b: usize,
    pub connection_result: FConnectionEvalResult,
}

/// Node in the cluster union stress graph.
#[derive(Clone, Debug, Default)]
pub struct FNode {
    pub mass: f64,
    pub center_of_mass: FVector,
    pub is_root: bool,
    pub value: f32,
    pub sum_of_mass_ratios: f64,
    pub weighted_center_of_mass: FVector,
}

impl FNode {
    /// Report whether this node represents an anchored root particle.
    pub fn is_root_node(&self) -> bool {
        self.is_root
    }

    /// Accumulate one mass ratio and its center-of-mass contribution.
    pub fn add_mass_contribution(&mut self, mass_ratio: f64, center_of_mass: FVector) {
        self.sum_of_mass_ratios += mass_ratio;
        for axis in 0..3 {
            self.weighted_center_of_mass[axis] += center_of_mass[axis] * mass_ratio;
        }
    }

    /// Compute the accumulated centroid of this node.
    pub fn get_center_of_mass(&self) -> FVector {
        if self.sum_of_mass_ratios <= 1e-12 {
            [0.; 3]
        } else {
            self.weighted_center_of_mass
                .map(|value| value / self.sum_of_mass_ratios)
        }
    }
}

/// Connectivity edge between two cluster stress nodes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FConnection {
    pub node_a: usize,
    pub node_b: usize,
    pub area: f32,
    pub center: FVector,
    pub normal: FVector,
}

/// Stress solver propagating mass from roots through a cluster connectivity graph.
#[derive(Clone, Debug)]
pub struct FClusterUnionStressSolver {
    total_mass: f64,
    strength: FChaosPhysicsMaterialStrength,
    strength_scalar: f32,
    nodes: Vec<FNode>,
    connections: Vec<FConnection>,
    results: Vec<FNodeEvalResult>,
}

impl Default for FClusterUnionStressSolver {
    /// Construct a solver with concrete-like material strength defaults.
    fn default() -> Self {
        Self {
            total_mass: 0.,
            strength: FChaosPhysicsMaterialStrength::default(),
            strength_scalar: 1.,
            nodes: Vec::new(),
            connections: Vec::new(),
            results: Vec::new(),
        }
    }
}

impl FClusterUnionStressSolver {
    /// Construct an empty stress solver.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the material strength and scalar used during evaluation.
    pub fn set_material_strength(
        &mut self,
        strength: FChaosPhysicsMaterialStrength,
        strength_scalar: f32,
    ) -> Result<(), String> {
        if !strength_scalar.is_finite() || strength_scalar <= 0. {
            return Err(format!("Invalid stress strength scalar {strength_scalar}"));
        }
        self.strength = strength;
        self.strength_scalar = strength_scalar;
        Ok(())
    }

    /// Set the total mass used to normalize node mass contributions.
    pub fn set_total_mass(&mut self, total_mass: f64) -> Result<(), String> {
        if !total_mass.is_finite() || total_mass <= 0. {
            return Err(format!("Invalid cluster total mass {total_mass}"));
        }
        self.total_mass = total_mass;
        Ok(())
    }

    /// Append one cluster node and return its index.
    pub fn add_node(
        &mut self,
        mass: f64,
        center_of_mass: FVector,
        is_root: bool,
    ) -> Result<usize, String> {
        if !mass.is_finite() || mass <= 0. || !center_of_mass.iter().all(|value| value.is_finite())
        {
            return Err(format!("Invalid cluster stress node mass {mass} or center"));
        }
        self.nodes.push(FNode {
            mass,
            center_of_mass,
            is_root,
            value: f32::MAX,
            sum_of_mass_ratios: 0.,
            weighted_center_of_mass: [0.; 3],
        });
        Ok(self.nodes.len() - 1)
    }

    /// Add a connectivity edge between two existing nodes.
    pub fn add_connection(
        &mut self,
        node_a: usize,
        node_b: usize,
        area: f32,
        center: FVector,
        normal: FVector,
    ) -> Result<(), String> {
        if node_a >= self.nodes.len() || node_b >= self.nodes.len() {
            return Err("Cluster connection references a missing node".into());
        }
        if !area.is_finite()
            || area < 0.
            || !center.iter().chain(&normal).all(|value| value.is_finite())
        {
            return Err("Cluster connection has invalid geometry".into());
        }
        self.connections.push(FConnection {
            node_a,
            node_b,
            area,
            center,
            normal,
        });
        Ok(())
    }

    /// Propagate node values and return connections that exceed their strength.
    pub fn solve(&mut self) -> Result<&[FNodeEvalResult], String> {
        if self.nodes.is_empty() {
            return Err("Cluster stress solver has no nodes".into());
        }
        if self.total_mass <= 0. {
            let total: f64 = self.nodes.iter().map(|node| node.mass).sum();
            self.total_mass = total;
        }
        self.compute_node_values();
        self.evaluate_nodes();
        Ok(&self.results)
    }

    /// Borrow the most recent failed-connection results.
    pub fn results(&self) -> &[FNodeEvalResult] {
        &self.results
    }

    /// Compute shortest mass-distance node values from root nodes.
    fn compute_node_values(&mut self) {
        for node in &mut self.nodes {
            node.value = f32::MAX;
            node.sum_of_mass_ratios = 0.;
            node.weighted_center_of_mass = [0.; 3];
        }
        for node in &mut self.nodes {
            if node.is_root {
                node.value = node.mass as f32;
            }
        }
        for _ in 0..self.nodes.len() {
            let mut changed = false;
            for connection in &self.connections {
                let a = connection.node_a;
                let b = connection.node_b;
                let value_a = self.nodes[a].value;
                let value_b = self.nodes[b].value;
                let mass_a = self.nodes[a].mass as f32;
                let mass_b = self.nodes[b].mass as f32;
                if value_a < f32::MAX && value_a + mass_b < value_b {
                    self.nodes[b].value = value_a + mass_b;
                    changed = true;
                }
                if value_b < f32::MAX && value_b + mass_a < value_a {
                    self.nodes[a].value = value_b + mass_a;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// Evaluate nodes from largest value to smallest and accumulate failed connections.
    fn evaluate_nodes(&mut self) {
        let connections = self.connections.clone();
        let mut order: Vec<usize> = (0..self.nodes.len()).collect();
        order.sort_by(|&left, &right| {
            self.nodes[right]
                .value
                .total_cmp(&self.nodes[left].value)
                .then(left.cmp(&right))
        });
        self.results.clear();
        for &node_index in &order {
            let mut node = self.nodes[node_index].clone();
            if self.total_mass > 0. {
                node.add_mass_contribution(node.mass / self.total_mass, node.center_of_mass);
            }
            self.nodes[node_index].sum_of_mass_ratios = node.sum_of_mass_ratios;
            self.nodes[node_index].weighted_center_of_mass = node.weighted_center_of_mass;
            let evaluation_mass = node.sum_of_mass_ratios * self.total_mass;
            let evaluation_center = node.get_center_of_mass();
            let mut propagating: Vec<(usize, f32)> = Vec::new();
            let mut total_area = 0.;
            for connection in &connections {
                let opposite = if connection.node_a == node_index {
                    connection.node_b
                } else if connection.node_b == node_index {
                    connection.node_a
                } else {
                    continue;
                };
                if self.nodes[opposite].value < node.value {
                    propagating.push((opposite, connection.area));
                    total_area += connection.area;
                }
            }
            if propagating.is_empty() || total_area <= 1e-5 {
                continue;
            }
            let count = propagating.len() as f64;
            for &(opposite, area) in &propagating {
                let opposite_center = self.nodes[opposite].center_of_mass;
                let connection_center: FVector = std::array::from_fn(|axis| {
                    (node.center_of_mass[axis] + opposite_center[axis]) * 0.5
                });
                let connection_normal: FVector =
                    std::array::from_fn(|axis| node.center_of_mass[axis] - opposite_center[axis]);
                let length = magnitude(connection_normal);
                let connection_normal = if length > 1e-12 {
                    connection_normal.map(|value| value / length)
                } else {
                    [0., 0., 1.]
                };
                let connection_result = evaluate_connection_stress(
                    &self.strength,
                    self.strength_scalar,
                    evaluation_mass * (area as f64 / total_area as f64),
                    evaluation_center,
                    area,
                    connection_center,
                    connection_normal,
                );
                if connection_result.has_failed() {
                    self.results.push(FNodeEvalResult {
                        node_a: node_index,
                        node_b: opposite,
                        connection_result,
                    });
                }
                let ratio = 1. / count;
                let opposite_node = &mut self.nodes[opposite];
                opposite_node.sum_of_mass_ratios += node.sum_of_mass_ratios * ratio;
                for axis in 0..3 {
                    opposite_node.weighted_center_of_mass[axis] +=
                        node.weighted_center_of_mass[axis] * ratio;
                }
            }
        }
    }
}

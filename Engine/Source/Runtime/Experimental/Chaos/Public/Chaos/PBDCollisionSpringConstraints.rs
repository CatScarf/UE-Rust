use ue_core::transform::FVector;

/// Closest point on a triangle with barycentric weights for its vertices.
#[derive(Clone, Copy, Debug)]
struct FClosestPoint {
    point: FVector,
    weights: [f64; 3],
}

/// Dot product of two vectors.
fn dot(left: FVector, right: FVector) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// Subtract two vectors component-wise.
fn subtract(left: FVector, right: FVector) -> FVector {
    std::array::from_fn(|axis| left[axis] - right[axis])
}

/// Compute the closest point on a triangle using barycentric weights.
fn closest_point_on_triangle(point: FVector, a: FVector, b: FVector, c: FVector) -> FClosestPoint {
    let ab = subtract(b, a);
    let ac = subtract(c, a);
    let ap = subtract(point, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0. && d2 <= 0. {
        return FClosestPoint {
            point: a,
            weights: [1., 0., 0.],
        };
    }
    let bp = subtract(point, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0. && d4 <= d3 {
        return FClosestPoint {
            point: b,
            weights: [0., 1., 0.],
        };
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        let v = d1 / (d1 - d3);
        let weights = [1. - v, v, 0.];
        return FClosestPoint {
            point: std::array::from_fn(|axis| a[axis] + ab[axis] * v),
            weights,
        };
    }
    let cp = subtract(point, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0. && d5 <= d6 {
        return FClosestPoint {
            point: c,
            weights: [0., 0., 1.],
        };
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        let w = d2 / (d2 - d6);
        let weights = [1. - w, 0., w];
        return FClosestPoint {
            point: std::array::from_fn(|axis| a[axis] + ac[axis] * w),
            weights,
        };
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && (d4 - d3) >= 0. && (d5 - d6) >= 0. {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        let weights = [0., 1. - w, w];
        return FClosestPoint {
            point: std::array::from_fn(|axis| b[axis] + (c[axis] - b[axis]) * w),
            weights,
        };
    }
    let denominator = 1. / (va + vb + vc);
    let v = vb * denominator;
    let w = vc * denominator;
    let u = 1. - v - w;
    FClosestPoint {
        point: std::array::from_fn(|axis| a[axis] * u + b[axis] * v + c[axis] * w),
        weights: [u, v, w],
    }
}

/// Vertex-face contact candidate between two triangles.
#[derive(Clone, Copy, Debug)]
struct FContactCandidate {
    vertex: usize,
    face: [usize; 3],
    weights: [f64; 3],
    normal: FVector,
    distance: f64,
}

/// Self-collision spring constraints between cloth triangle elements.
#[derive(Clone, Debug)]
pub struct FPBDCollisionSpringConstraints {
    particle_offset: usize,
    particle_count: usize,
    elements: Vec<[usize; 3]>,
    disabled_elements: Vec<[usize; 2]>,
    rest_positions: Option<Vec<FVector>>,
    thickness: f64,
    stiffness: f64,
    friction_coefficient: f64,
    proximity_stiffness: f64,
}

impl FPBDCollisionSpringConstraints {
    /// Construct self-collision constraints over local triangle elements.
    pub fn new(
        particle_offset: usize,
        particle_count: usize,
        elements: Vec<[usize; 3]>,
        thickness: f64,
        stiffness: f64,
    ) -> Result<Self, String> {
        if !thickness.is_finite() || thickness < 0. || !stiffness.is_finite() || stiffness < 0. {
            return Err("Self-collision thickness and stiffness must be non-negative".into());
        }
        for element in &elements {
            if element.iter().any(|&index| index >= particle_count) {
                return Err("Self-collision element references a particle outside range".into());
            }
        }
        Ok(Self {
            particle_offset,
            particle_count,
            elements,
            disabled_elements: Vec::new(),
            rest_positions: None,
            thickness,
            stiffness: stiffness.clamp(0., 1.),
            friction_coefficient: 0.,
            proximity_stiffness: 1.,
        })
    }

    /// Return the current collision thickness.
    pub fn get_thickness(&self) -> f64 {
        self.thickness
    }

    /// Replace the collision thickness.
    pub fn set_thickness(&mut self, thickness: f64) -> Result<(), String> {
        if !thickness.is_finite() || thickness < 0. {
            return Err(format!("Invalid self-collision thickness {thickness}"));
        }
        self.thickness = thickness;
        Ok(())
    }

    /// Return the current self-collision stiffness fraction.
    pub fn get_stiffness(&self) -> f64 {
        self.stiffness
    }

    /// Replace the self-collision stiffness fraction.
    pub fn set_stiffness(&mut self, stiffness: f64) -> Result<(), String> {
        if !stiffness.is_finite() || !(0. ..=1.).contains(&stiffness) {
            return Err(format!("Invalid self-collision stiffness {stiffness}"));
        }
        self.stiffness = stiffness;
        Ok(())
    }

    /// Return the current friction coefficient.
    pub fn get_friction_coefficient(&self) -> f64 {
        self.friction_coefficient
    }

    /// Replace the friction coefficient clamped to the upstream range.
    pub fn set_friction_coefficient(&mut self, friction: f64) -> Result<(), String> {
        if !friction.is_finite() {
            return Err(format!("Invalid self-collision friction {friction}"));
        }
        self.friction_coefficient = friction.clamp(0., 1.);
        Ok(())
    }

    /// Replace the proximity stiffness.
    pub fn set_proximity_stiffness(&mut self, stiffness: f64) -> Result<(), String> {
        if !stiffness.is_finite() || stiffness < 0. {
            return Err(format!("Invalid proximity stiffness {stiffness}"));
        }
        self.proximity_stiffness = stiffness;
        Ok(())
    }

    /// Replace the disabled triangle-pair list.
    pub fn set_disabled_elements(&mut self, disabled: Vec<[usize; 2]>) {
        self.disabled_elements = disabled;
    }

    /// Store the rest positions used by proximity checks.
    pub fn set_rest_positions(&mut self, rest_positions: Vec<FVector>) {
        self.rest_positions = Some(rest_positions);
    }

    /// Borrow the self-collision triangle elements.
    pub fn get_elements(&self) -> &[[usize; 3]] {
        &self.elements
    }

    /// Borrow optional rest positions.
    pub fn get_rest_positions(&self) -> Option<&[FVector]> {
        self.rest_positions.as_deref()
    }

    /// Return the particle offset used to translate local element indices.
    pub fn get_offset(&self) -> usize {
        self.particle_offset
    }

    /// Return the number of particles covered by the constraint.
    pub fn get_num_particles(&self) -> usize {
        self.particle_count
    }

    /// Apply self-collision projections for the specified iteration count.
    pub fn apply(
        &self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        iterations: usize,
    ) -> Result<(), String> {
        if iterations == 0 {
            return Ok(());
        }
        if positions.len() < self.particle_offset + self.particle_count
            || inverse_masses.len() < self.particle_offset + self.particle_count
        {
            return Err("Self-collision particle arrays are too small".into());
        }
        for _ in 0..iterations {
            for (left_index, left) in self.elements.iter().enumerate() {
                for (right_index, right) in self.elements.iter().enumerate().skip(left_index + 1) {
                    if self
                        .disabled_elements
                        .iter()
                        .any(|pair| pair[0] == left_index && pair[1] == right_index)
                    {
                        continue;
                    }
                    if left.iter().any(|index| right.contains(index)) {
                        continue;
                    }
                    let Some(candidate) = self.find_contact(positions, left, right) else {
                        continue;
                    };
                    if candidate.distance >= self.thickness {
                        continue;
                    }
                    let penetration = self.thickness - candidate.distance;
                    let vertex_global = candidate.vertex + self.particle_offset;
                    let face_global: [usize; 3] =
                        std::array::from_fn(|slot| candidate.face[slot] + self.particle_offset);
                    let mut denominator = inverse_masses[vertex_global].max(0.);
                    for slot in 0..3 {
                        denominator += inverse_masses[face_global[slot]].max(0.)
                            * candidate.weights[slot]
                            * candidate.weights[slot];
                    }
                    if denominator <= 1e-12 {
                        continue;
                    }
                    let lambda = penetration * self.stiffness / denominator;
                    for axis in 0..3 {
                        positions[vertex_global][axis] +=
                            candidate.normal[axis] * lambda * inverse_masses[vertex_global].max(0.);
                        for slot in 0..3 {
                            positions[face_global[slot]][axis] -= candidate.normal[axis]
                                * lambda
                                * candidate.weights[slot]
                                * inverse_masses[face_global[slot]].max(0.);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Find the closest vertex-face contact between two triangles.
    fn find_contact(
        &self,
        positions: &[FVector],
        left: &[usize; 3],
        right: &[usize; 3],
    ) -> Option<FContactCandidate> {
        let mut best: Option<FContactCandidate> = None;
        for (vertex_element, face_element) in [(left, right), (right, left)] {
            let face_points = [
                positions[face_element[0] + self.particle_offset],
                positions[face_element[1] + self.particle_offset],
                positions[face_element[2] + self.particle_offset],
            ];
            let normal_raw = {
                let a = subtract(face_points[1], face_points[0]);
                let b = subtract(face_points[2], face_points[0]);
                [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                ]
            };
            let normal_length = normal_raw[0].hypot(normal_raw[1]).hypot(normal_raw[2]);
            let face_normal = if normal_length > 1e-18 {
                normal_raw.map(|value| value / normal_length)
            } else {
                [0., 0., 1.]
            };
            for &vertex_local in vertex_element {
                let vertex = vertex_local + self.particle_offset;
                let point = positions[vertex];
                let closest = closest_point_on_triangle(
                    point,
                    face_points[0],
                    face_points[1],
                    face_points[2],
                );
                let delta = subtract(point, closest.point);
                let distance = delta[0].hypot(delta[1]).hypot(delta[2]);
                let normal = if distance > 1e-9 {
                    delta.map(|value| value / distance)
                } else {
                    face_normal
                };
                let candidate = FContactCandidate {
                    vertex: vertex_local,
                    face: *face_element,
                    weights: closest.weights,
                    normal,
                    distance,
                };
                if best
                    .as_ref()
                    .is_none_or(|current| candidate.distance < current.distance)
                {
                    best = Some(candidate);
                }
            }
        }
        best
    }
}

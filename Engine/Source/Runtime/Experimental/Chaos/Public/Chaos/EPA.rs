use ue_core::transform::FVector;

use crate::box3::FImplicitBox3;

/// Result code of the expanding polytope algorithm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EEPAResult {
    Ok,
    MaxIterations,
    Degenerate,
    BadInitialSimplex,
    NoValidContact,
}

/// Contact data returned by the EPA overlap solver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FEPAResult {
    pub result: EEPAResult,
    pub penetration: f64,
    pub direction: FVector,
    pub witness_a: FVector,
    pub witness_b: FVector,
}

impl Default for FEPAResult {
    /// Construct a failed EPA result with zero contact information.
    fn default() -> Self {
        Self {
            result: EEPAResult::NoValidContact,
            penetration: 0.,
            direction: [0.; 3],
            witness_a: [0.; 3],
            witness_b: [0.; 3],
        }
    }
}

/// One convex hull face stored as Minkowski vertex indices.
#[derive(Clone, Copy, Debug)]
struct FEPAEntry {
    indices: [usize; 3],
    normal: FVector,
    distance: f64,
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

/// Subtract two vectors component-wise.
fn subtract(left: FVector, right: FVector) -> FVector {
    std::array::from_fn(|axis| left[axis] - right[axis])
}

/// Compute a vector magnitude.
fn magnitude(value: FVector) -> f64 {
    value[0].hypot(value[1]).hypot(value[2])
}

/// Build all supporting hull faces for the supplied Minkowski vertices.
fn build_hull_faces(vertices: &[(FVector, FVector)]) -> Vec<FEPAEntry> {
    let minkowski: Vec<FVector> = vertices
        .iter()
        .map(|&(point_a, point_b)| subtract(point_a, point_b))
        .collect();
    let mut faces = Vec::new();
    for (i, left) in minkowski.iter().enumerate() {
        for (j, middle) in minkowski.iter().enumerate().skip(i + 1) {
            for (k, right) in minkowski.iter().enumerate().skip(j + 1) {
                let mut normal = cross(subtract(*middle, *left), subtract(*right, *left));
                let length = magnitude(normal);
                if length <= 1e-12 {
                    continue;
                }
                normal = normal.map(|value| value / length);
                let mut max_side = f64::NEG_INFINITY;
                let mut min_side = f64::INFINITY;
                for (slot, point) in minkowski.iter().enumerate() {
                    if slot == i || slot == j || slot == k {
                        continue;
                    }
                    let side = dot(normal, subtract(*point, *left));
                    max_side = max_side.max(side);
                    min_side = min_side.min(side);
                }
                if max_side > 1e-9 && min_side < -1e-9 {
                    continue;
                }
                if max_side > 1e-9 {
                    normal = normal.map(|value| -value);
                }
                let distance = dot(normal, *left);
                faces.push(FEPAEntry {
                    indices: [i, j, k],
                    normal,
                    distance,
                });
            }
        }
    }
    faces
}

/// Compute barycentric witness points on the closest face.
fn closest_face_witness(vertices: &[(FVector, FVector)], face: FEPAEntry) -> (FVector, FVector) {
    let m0 = subtract(vertices[face.indices[0]].0, vertices[face.indices[0]].1);
    let m1 = subtract(vertices[face.indices[1]].0, vertices[face.indices[1]].1);
    let m2 = subtract(vertices[face.indices[2]].0, vertices[face.indices[2]].1);
    let v0 = subtract(m1, m0);
    let v1 = subtract(m2, m0);
    let target = face.normal.map(|value| -value * face.distance);
    let v2 = subtract(target, m0);
    let d00 = dot(v0, v0);
    let d01 = dot(v0, v1);
    let d11 = dot(v1, v1);
    let d20 = dot(v2, v0);
    let d21 = dot(v2, v1);
    let denominator = d00 * d11 - d01 * d01;
    let (u, v, w) = if denominator.abs() > 1e-18 {
        let v = (d11 * d20 - d01 * d21) / denominator;
        let w = (d00 * d21 - d01 * d20) / denominator;
        ((1. - v - w).clamp(0., 1.), v, w)
    } else {
        (1. / 3., 1. / 3., 1. / 3.)
    };
    let weights = [u, v, w];
    let mut witness_a = [0.; 3];
    let mut witness_b = [0.; 3];
    for (slot, &index) in face.indices.iter().enumerate() {
        for axis in 0..3 {
            witness_a[axis] += vertices[index].0[axis] * weights[slot];
            witness_b[axis] += vertices[index].1[axis] * weights[slot];
        }
    }
    (witness_a, witness_b)
}

/// Run EPA on two box shapes and return the minimum translation distance contact.
pub fn epa(box_a: &FImplicitBox3, box_b: &FImplicitBox3, eps: f64) -> FEPAResult {
    if !eps.is_finite() || eps <= 0. {
        return FEPAResult {
            result: EEPAResult::Degenerate,
            ..FEPAResult::default()
        };
    }
    let directions: [FVector; 14] = [
        [1., 0., 0.],
        [-1., 0., 0.],
        [0., 1., 0.],
        [0., -1., 0.],
        [0., 0., 1.],
        [0., 0., -1.],
        [1., 1., 1.],
        [1., 1., -1.],
        [1., -1., 1.],
        [1., -1., -1.],
        [-1., 1., 1.],
        [-1., 1., -1.],
        [-1., -1., 1.],
        [-1., -1., -1.],
    ];
    let mut vertices: Vec<(FVector, FVector)> = directions
        .iter()
        .map(|direction| {
            (
                box_a.support(*direction),
                box_b.support(direction.map(|value| -value)),
            )
        })
        .collect();
    let mut faces = build_hull_faces(&vertices);
    let initial_min = faces
        .iter()
        .map(|face| face.distance)
        .fold(f64::INFINITY, f64::min);
    if !initial_min.is_finite() || initial_min <= 0. {
        return FEPAResult {
            result: EEPAResult::BadInitialSimplex,
            ..FEPAResult::default()
        };
    }
    for _ in 0..64 {
        let Some(face) = faces
            .iter()
            .min_by(|left, right| left.distance.total_cmp(&right.distance))
            .copied()
        else {
            return FEPAResult {
                result: EEPAResult::Degenerate,
                ..FEPAResult::default()
            };
        };
        let witness_a = box_a.support(face.normal);
        let witness_b = box_b.support(face.normal.map(|value| -value));
        let minkowski = subtract(witness_a, witness_b);
        let support_distance = dot(face.normal, minkowski);
        let duplicate = vertices.iter().any(|&(point_a, point_b)| {
            magnitude(subtract(subtract(point_a, point_b), minkowski)) <= eps * 1e-2
        });
        if support_distance - face.distance <= eps || duplicate {
            let (face_a, face_b) = closest_face_witness(&vertices, face);
            return FEPAResult {
                result: EEPAResult::Ok,
                penetration: face.distance,
                direction: face.normal,
                witness_a: face_a,
                witness_b: face_b,
            };
        }
        vertices.push((witness_a, witness_b));
        faces = build_hull_faces(&vertices);
    }
    let Some(face) = faces
        .iter()
        .min_by(|left, right| left.distance.total_cmp(&right.distance))
        .copied()
    else {
        return FEPAResult {
            result: EEPAResult::Degenerate,
            ..FEPAResult::default()
        };
    };
    let (face_a, face_b) = closest_face_witness(&vertices, face);
    FEPAResult {
        result: EEPAResult::MaxIterations,
        penetration: face.distance,
        direction: face.normal,
        witness_a: face_a,
        witness_b: face_b,
    }
}

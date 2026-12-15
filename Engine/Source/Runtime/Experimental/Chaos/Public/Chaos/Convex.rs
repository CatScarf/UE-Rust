use std::collections::BTreeSet;

use ue_core::transform::FVector;

use crate::{FAABB3, FImplicitBox3};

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

/// Compute the area vector of a closed polygon.
fn polygon_area_vector(points: &[FVector], face: &[usize]) -> FVector {
    let mut area = [0.; 3];
    for index in 0..face.len() {
        let current = points[face[index]];
        let next = points[face[(index + 1) % face.len()]];
        let edge = cross(current, next);
        for axis in 0..3 {
            area[axis] += edge[axis];
        }
    }
    area
}

/// Compute the average location of a face polygon.
fn face_center(points: &[FVector], face: &[usize]) -> FVector {
    let mut center = [0.; 3];
    for &index in face {
        for axis in 0..3 {
            center[axis] += points[index][axis];
        }
    }
    let scale = 1. / face.len() as f64;
    center.map(|value| value * scale)
}

/// Compute the closest point on a triangle to one query point.
fn closest_point_on_triangle(point: FVector, a: FVector, b: FVector, c: FVector) -> FVector {
    let ab = subtract(b, a);
    let ac = subtract(c, a);
    let ap = subtract(point, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let bp = subtract(point, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        let v = d1 / (d1 - d3);
        return std::array::from_fn(|axis| a[axis] + ab[axis] * v);
    }
    let cp = subtract(point, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        let w = d2 / (d2 - d6);
        return std::array::from_fn(|axis| a[axis] + ac[axis] * w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return std::array::from_fn(|axis| b[axis] + (c[axis] - b[axis]) * w);
    }
    let denominator = va + vb + vc;
    if !denominator.is_finite() || denominator.abs() <= f64::EPSILON {
        return a;
    }
    let v = vb / denominator;
    let w = vc / denominator;
    std::array::from_fn(|axis| a[axis] + ab[axis] * v + ac[axis] * w)
}

/// Convex polyhedron with outward-oriented polygon faces and cached normals.
#[derive(Clone, Debug)]
pub struct FConvex {
    points: Vec<FVector>,
    faces: Vec<Vec<usize>>,
    normals: Vec<FVector>,
    edges: Vec<(usize, usize)>,
    bounds: FAABB3,
}

impl FConvex {
    /// Build a centered box hull from positive half extents.
    pub fn from_box(extent: FVector) -> Result<Self, String> {
        if extent
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.)
        {
            return Err(format!("Invalid convex box half extents {extent:?}"));
        }
        let box3 = FImplicitBox3::axis_aligned([0.; 3], extent)
            .map_err(|error| format!("Failed to build box hull source: {error}"))?;
        let faces = FImplicitBox3::FACES
            .iter()
            .map(|face| face.to_vec())
            .collect();
        Self::from_faces(box3.vertices().to_vec(), faces)
    }

    /// Build a hull from a point cloud using the incremental convex builder.
    pub fn from_point_cloud(points: &[FVector]) -> Result<Self, String> {
        let faces = crate::convex_builder::build(points)
            .map_err(|error| format!("Failed to build convex hull: {error}"))?;
        Self::from_triangles(points, &faces)
    }

    /// Build a hull from indexed triangle faces.
    pub fn from_triangles(points: &[FVector], faces: &[[usize; 3]]) -> Result<Self, String> {
        let faces = faces.iter().map(|face| face.to_vec()).collect();
        Self::from_faces(points.to_vec(), faces)
    }

    /// Validate polygon faces, orient them outward and cache edges and bounds.
    pub fn from_faces(points: Vec<FVector>, faces: Vec<Vec<usize>>) -> Result<Self, String> {
        if points.len() < 4 || faces.len() < 4 {
            return Err("Convex hull requires at least four points and four faces".into());
        }
        if points
            .iter()
            .any(|point| !point.iter().all(|value| value.is_finite()))
        {
            return Err("Convex hull contains non-finite points".into());
        }
        let mut centroid = [0.; 3];
        for &point in &points {
            for axis in 0..3 {
                centroid[axis] += point[axis];
            }
        }
        let inverse_points = 1. / points.len() as f64;
        centroid = centroid.map(|value| value * inverse_points);
        let scale = points
            .iter()
            .map(|point| {
                let offset = subtract(*point, centroid);
                dot(offset, offset).sqrt()
            })
            .fold(1_f64, f64::max);
        let tolerance = scale * 1e-6;

        let mut normals = Vec::with_capacity(faces.len());
        let mut oriented_faces = Vec::with_capacity(faces.len());
        for (face_index, mut face) in faces.into_iter().enumerate() {
            if face.len() < 3 {
                return Err(format!(
                    "Convex hull face {face_index} has too few vertices"
                ));
            }
            if face.iter().any(|&index| index >= points.len()) {
                return Err(format!(
                    "Convex hull face {face_index} references a missing vertex"
                ));
            }
            let area = polygon_area_vector(&points, &face);
            let length = dot(area, area).sqrt();
            if !length.is_finite() || length <= tolerance * tolerance {
                return Err(format!("Convex hull face {face_index} is degenerate"));
            }
            let center = face_center(&points, &face);
            let mut normal = area.map(|value| value / length);
            if dot(normal, subtract(center, centroid)) < 0. {
                face.reverse();
                normal = normal.map(|value| -value);
            }
            oriented_faces.push(face);
            normals.push(normal);
        }

        for (face_index, face) in oriented_faces.iter().enumerate() {
            let origin = points[face[0]];
            let normal = normals[face_index];
            for &point in &points {
                let distance = dot(normal, subtract(point, origin));
                if distance > tolerance {
                    return Err(format!(
                        "Convex hull face {face_index} does not bound vertex cloud"
                    ));
                }
            }
        }

        let mut edge_set = BTreeSet::new();
        for face in &oriented_faces {
            for index in 0..face.len() {
                let left = face[index];
                let right = face[(index + 1) % face.len()];
                edge_set.insert((left.min(right), left.max(right)));
            }
        }
        let bounds = FAABB3::from_points(&points);
        Ok(Self {
            points,
            faces: oriented_faces,
            normals,
            edges: edge_set.into_iter().collect(),
            bounds,
        })
    }

    /// Borrow the local hull vertices.
    pub fn points(&self) -> &[FVector] {
        &self.points
    }

    /// Borrow the outward-oriented face vertex loops.
    pub fn faces(&self) -> &[Vec<usize>] {
        &self.faces
    }

    /// Borrow the local outward face normals.
    pub fn normals(&self) -> &[FVector] {
        &self.normals
    }

    /// Borrow the unique undirected hull edges.
    pub fn edges(&self) -> &[(usize, usize)] {
        &self.edges
    }

    /// Return the local bounds covering every hull vertex.
    pub fn bounds(&self) -> FAABB3 {
        self.bounds
    }

    /// Select the hull vertex furthest along a local direction.
    pub fn support(&self, direction: FVector) -> Option<FVector> {
        let magnitude = direction[0].hypot(direction[1]).hypot(direction[2]);
        if !magnitude.is_finite() || magnitude <= f64::EPSILON {
            return None;
        }
        self.points
            .iter()
            .copied()
            .max_by(|left, right| dot(*left, direction).total_cmp(&dot(*right, direction)))
    }

    /// Report whether a local point lies inside or on the hull.
    pub fn contains(&self, point: FVector) -> bool {
        let tolerance = 1e-7 * (1. + self.bounds.extents().into_iter().fold(0., f64::max));
        self.faces.iter().enumerate().all(|(index, face)| {
            dot(self.normals[index], subtract(point, self.points[face[0]])) <= tolerance
        })
    }

    /// Compute the closest point on the hull boundary to a local query point.
    pub fn closest_point(&self, point: FVector) -> Option<FVector> {
        let mut best: Option<(f64, FVector)> = None;
        for face in &self.faces {
            let anchor = self.points[face[0]];
            for index in 1..face.len() - 1 {
                let candidate = closest_point_on_triangle(
                    point,
                    anchor,
                    self.points[face[index]],
                    self.points[face[index + 1]],
                );
                let offset = subtract(candidate, point);
                let distance = dot(offset, offset);
                if best.is_none_or(|(current, _)| distance < current) {
                    best = Some((distance, candidate));
                }
            }
        }
        best.map(|(_, point)| point)
    }

    /// Compute the enclosed volume from outward-oriented triangle fans.
    pub fn volume(&self) -> f64 {
        let mut volume = 0.;
        for face in &self.faces {
            let anchor = self.points[face[0]];
            for index in 1..face.len() - 1 {
                let second = self.points[face[index]];
                let third = self.points[face[index + 1]];
                volume += dot(anchor, cross(second, third)) / 6.;
            }
        }
        volume.abs()
    }

    /// Compute the center of mass and inertia tensor about that center.
    pub fn mass_properties(&self, mass: f64) -> Option<(FVector, [[f64; 3]; 3])> {
        if !mass.is_finite() || mass <= 0. {
            return None;
        }
        let mut volume = 0.;
        let mut moment = [0.; 3];
        let mut covariance = [[0.; 3]; 3];
        for face in &self.faces {
            let anchor = self.points[face[0]];
            for index in 1..face.len() - 1 {
                let second = self.points[face[index]];
                let third = self.points[face[index + 1]];
                let tetra = dot(anchor, cross(second, third)) / 6.;
                volume += tetra;
                let sum: FVector =
                    std::array::from_fn(|axis| anchor[axis] + second[axis] + third[axis]);
                for axis in 0..3 {
                    moment[axis] += tetra * sum[axis] * 0.25;
                }
                for row in 0..3 {
                    for column in 0..3 {
                        let square_sum = anchor[row] * anchor[column]
                            + second[row] * second[column]
                            + third[row] * third[column];
                        covariance[row][column] +=
                            tetra * (square_sum + sum[row] * sum[column]) / 20.;
                    }
                }
            }
        }
        if !volume.is_finite() || volume.abs() <= 1e-12 {
            return None;
        }
        let density = mass / volume;
        let center: FVector = moment.map(|value| value / volume);
        let trace = covariance[0][0] + covariance[1][1] + covariance[2][2];
        let center_squared = dot(center, center);
        let mut inertia = [[0.; 3]; 3];
        for row in 0..3 {
            for column in 0..3 {
                let origin =
                    density * (if row == column { trace } else { 0. } - covariance[row][column]);
                let shift = mass
                    * (if row == column { center_squared } else { 0. }
                        - center[row] * center[column]);
                inertia[row][column] = origin - shift;
            }
        }
        Some((center, inertia))
    }
}

use ue_core::transform::{FTransform, FVector};

use crate::{FContactPoint, FConvexHull, FManifold};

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

/// Transform a local point into world space using a rigid transform.
pub(crate) fn transform_point(transform: &FTransform, point: FVector) -> FVector {
    let rotated = transform.rotation.rotate(point);
    std::array::from_fn(|axis| rotated[axis] + transform.translation[axis])
}

/// Transform a local point back into the local frame of a rigid transform.
pub(crate) fn inverse_transform_point(transform: &FTransform, point: FVector) -> FVector {
    let offset = subtract(point, transform.translation);
    transform.rotation.inverse().rotate(offset)
}

/// Closest boundary point and signed distance from a point to a convex hull.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FClosestConvexPoint {
    pub point: FVector,
    pub signed_distance: f64,
    pub outward_normal: FVector,
}

/// Compute the closest hull point, signed distance and outward normal in world space.
pub(crate) fn closest_point_on_convex(
    hull: &FConvexHull,
    pose: &FTransform,
    point: FVector,
) -> Option<FClosestConvexPoint> {
    let local = inverse_transform_point(pose, point);
    let closest_local = hull.closest_point(local)?;
    let offset = subtract(local, closest_local);
    let distance = magnitude(offset);
    let inside = hull.contains(local);
    let fallback = hull.normals().first().copied().unwrap_or([0., 0., 1.]);
    let (outward_local, signed_distance) = if distance <= 1e-10 {
        (fallback, 0.)
    } else if inside {
        (offset.map(|value| -value / distance), -distance)
    } else {
        (offset.map(|value| value / distance), distance)
    };
    let point = transform_point(pose, closest_local);
    Some(FClosestConvexPoint {
        point,
        signed_distance,
        outward_normal: pose.rotation.rotate(outward_local),
    })
}

/// Build a single contact from a sphere against a convex hull.
pub(crate) fn sphere_convex_contact(
    center: FVector,
    radius: f64,
    hull: &FConvexHull,
    pose: &FTransform,
) -> Option<(FVector, FContactPoint)> {
    let closest = closest_point_on_convex(hull, pose, center)?;
    let normal = closest.outward_normal.map(|value| -value);
    let separation = closest.signed_distance - radius;
    if separation > 0. {
        return None;
    }
    let location = if closest.signed_distance >= 0. {
        let surface: FVector = std::array::from_fn(|axis| center[axis] + normal[axis] * radius);
        std::array::from_fn(|axis| (surface[axis] + closest.point[axis]) * 0.5)
    } else {
        closest.point
    };
    Some((
        normal,
        FContactPoint {
            location,
            separation,
        },
    ))
}

/// World-space convex hull with transformed vertices and normals.
struct FConvexWorld<'a> {
    hull: &'a FConvexHull,
    vertices: Vec<FVector>,
    normals: Vec<FVector>,
    center: FVector,
}

impl<'a> FConvexWorld<'a> {
    /// Transform hull vertices and normals into world space.
    fn new(hull: &'a FConvexHull, pose: &FTransform) -> Self {
        let vertices: Vec<FVector> = hull
            .points()
            .iter()
            .map(|point| transform_point(pose, *point))
            .collect();
        let normals: Vec<FVector> = hull
            .normals()
            .iter()
            .map(|normal| pose.rotation.rotate(*normal))
            .collect();
        let mut center = [0.; 3];
        for &vertex in &vertices {
            for axis in 0..3 {
                center[axis] += vertex[axis];
            }
        }
        if !vertices.is_empty() {
            let inverse = 1. / vertices.len() as f64;
            center = center.map(|value| value * inverse);
        }
        Self {
            hull,
            vertices,
            normals,
            center,
        }
    }

    /// Project all vertices onto an axis and return the interval limits.
    fn interval(&self, axis: FVector) -> (f64, f64) {
        let mut minimum = f64::INFINITY;
        let mut maximum = f64::NEG_INFINITY;
        for &vertex in &self.vertices {
            let projection = dot(vertex, axis);
            minimum = minimum.min(projection);
            maximum = maximum.max(projection);
        }
        (minimum, maximum)
    }
}

/// Candidate separating axis and the feature pair that produced it.
#[derive(Clone, Copy, Debug)]
enum FContactSource {
    FaceA(usize),
    FaceB(usize),
    Edge((usize, usize), (usize, usize)),
}

/// Best separating axis found while testing face and edge pairs.
struct FAxisBest {
    axis: FVector,
    overlap: f64,
    source: FContactSource,
}

/// Test one axis, rejecting the pair when the projections are disjoint.
fn consider_axis(
    a: &FConvexWorld<'_>,
    b: &FConvexWorld<'_>,
    axis: FVector,
    source: Option<FContactSource>,
    center_offset: FVector,
    best: &mut Option<FAxisBest>,
) -> bool {
    let (min_a, max_a) = a.interval(axis);
    let (min_b, max_b) = b.interval(axis);
    if max_a < min_b || max_b < min_a {
        return false;
    }
    let Some(source) = source else {
        return true;
    };
    let overlap = (max_a.min(max_b) - min_a.max(min_b)).max(0.);
    let axis = if dot(center_offset, axis) < 0. {
        axis.map(|value| -value)
    } else {
        axis
    };
    if best
        .as_ref()
        .is_none_or(|current| overlap < current.overlap)
    {
        *best = Some(FAxisBest {
            axis,
            overlap,
            source,
        });
    }
    true
}

/// Clip a polygon against the half-space behind a plane.
fn clip_polygon(polygon: &[FVector], plane_point: FVector, plane_normal: FVector) -> Vec<FVector> {
    let mut output = Vec::new();
    let Some(&last) = polygon.last() else {
        return output;
    };
    let mut previous = last;
    let mut previous_distance = dot(plane_normal, subtract(previous, plane_point));
    for &current in polygon {
        let current_distance = dot(plane_normal, subtract(current, plane_point));
        if current_distance <= 0. {
            if previous_distance > 0. {
                let scale = previous_distance / (previous_distance - current_distance);
                output.push(std::array::from_fn(|axis| {
                    previous[axis] + (current[axis] - previous[axis]) * scale
                }));
            }
            output.push(current);
        } else if previous_distance <= 0. {
            let scale = previous_distance / (previous_distance - current_distance);
            output.push(std::array::from_fn(|axis| {
                previous[axis] + (current[axis] - previous[axis]) * scale
            }));
        }
        previous = current;
        previous_distance = current_distance;
    }
    output
}

/// Select the incident face most opposed to a reference face normal.
fn incident_face(incident: &FConvexWorld<'_>, reference_normal: FVector) -> Option<usize> {
    incident
        .normals
        .iter()
        .enumerate()
        .min_by(|(left_index, left), (right_index, right)| {
            dot(**left, reference_normal)
                .total_cmp(&dot(**right, reference_normal))
                .then(left_index.cmp(right_index))
        })
        .map(|(index, _)| index)
}

/// Generate clipped contact points between two convex faces.
fn face_manifold(
    reference: &FConvexWorld<'_>,
    reference_face: usize,
    incident: &FConvexWorld<'_>,
    reference_is_a: bool,
    normal_hint: FVector,
) -> Option<FManifold> {
    let reference_normal = *reference.normals.get(reference_face)?;
    let reference_indices = reference.hull.faces().get(reference_face)?;
    let incident_index = incident_face(incident, reference_normal)?;
    let incident_indices = incident.hull.faces().get(incident_index)?;
    let mut polygon: Vec<FVector> = incident_indices
        .iter()
        .map(|&index| incident.vertices[index])
        .collect();
    let first_reference = *reference_indices.first()?;
    let plane_point = reference.vertices[first_reference];
    for index in 0..reference_indices.len() {
        let start = reference.vertices[reference_indices[index]];
        let end = reference.vertices[reference_indices[(index + 1) % reference_indices.len()]];
        let side = cross(subtract(end, start), reference_normal);
        let length = magnitude(side);
        if length <= 1e-12 {
            continue;
        }
        let side = side.map(|value| value / length);
        polygon = clip_polygon(&polygon, start, side);
        if polygon.is_empty() {
            return None;
        }
    }
    let normal = if reference_is_a {
        reference_normal
    } else {
        reference_normal.map(|value| -value)
    };
    if dot(normal, normal_hint) < 0. {
        return None;
    }
    let mut points: Vec<FContactPoint> = Vec::new();
    for point in polygon {
        let separation = dot(reference_normal, subtract(point, plane_point));
        if separation > 1e-6 {
            continue;
        }
        let location: FVector =
            std::array::from_fn(|axis| point[axis] - reference_normal[axis] * separation * 0.5);
        if points.iter().any(|existing| {
            let offset = subtract(existing.location, location);
            dot(offset, offset) <= 1e-12
        }) {
            continue;
        }
        points.push(FContactPoint {
            location,
            separation: separation.min(0.),
        });
    }
    if points.is_empty() {
        return None;
    }
    Some(FManifold { normal, points })
}

/// Compute the closest points between two finite line segments.
pub(crate) fn closest_points_segments(
    start_a: FVector,
    end_a: FVector,
    start_b: FVector,
    end_b: FVector,
) -> (FVector, FVector) {
    let direction_a = subtract(end_a, start_a);
    let direction_b = subtract(end_b, start_b);
    let offset = subtract(start_a, start_b);
    let length_a = dot(direction_a, direction_a);
    let length_b = dot(direction_b, direction_b);
    let epsilon = 1e-12;
    let (mut parameter_a, mut parameter_b) = if length_a <= epsilon && length_b <= epsilon {
        (0., 0.)
    } else if length_a <= epsilon {
        let raw = (dot(direction_b, offset) / length_b).clamp(0., 1.);
        (0., raw)
    } else if length_b <= epsilon {
        let raw = (-dot(direction_a, offset) / length_a).clamp(0., 1.);
        (raw, 0.)
    } else {
        let projected_a = dot(direction_a, offset);
        let projected_b = dot(direction_b, offset);
        let mix = dot(direction_a, direction_b);
        let denominator = length_a * length_b - mix * mix;
        let raw_a = if denominator.abs() <= epsilon {
            0.
        } else {
            ((mix * projected_b - projected_a * length_b) / denominator).clamp(0., 1.)
        };
        let raw_b = (mix * raw_a + projected_b) / length_b;
        if raw_b < 0. {
            (clamp_unit(-projected_a / length_a), 0.)
        } else if raw_b > 1. {
            (clamp_unit((mix - projected_a) / length_a), 1.)
        } else {
            (raw_a, raw_b)
        }
    };
    parameter_a = clamp_unit(parameter_a);
    parameter_b = clamp_unit(parameter_b);
    let point_a: FVector =
        std::array::from_fn(|axis| start_a[axis] + direction_a[axis] * parameter_a);
    let point_b: FVector =
        std::array::from_fn(|axis| start_b[axis] + direction_b[axis] * parameter_b);
    (point_a, point_b)
}

/// Clamp a segment parameter into the unit interval.
fn clamp_unit(value: f64) -> f64 {
    value.clamp(0., 1.)
}

/// Generate a single manifold from the closest pair of hull edges.
fn edge_manifold(
    a: &FConvexWorld<'_>,
    b: &FConvexWorld<'_>,
    edge_a: (usize, usize),
    edge_b: (usize, usize),
    best: &FAxisBest,
) -> Option<FManifold> {
    let (point_a, point_b) = closest_points_segments(
        *a.vertices.get(edge_a.0)?,
        *a.vertices.get(edge_a.1)?,
        *b.vertices.get(edge_b.0)?,
        *b.vertices.get(edge_b.1)?,
    );
    let location: FVector = std::array::from_fn(|axis| (point_a[axis] + point_b[axis]) * 0.5);
    Some(FManifold {
        normal: best.axis,
        points: vec![FContactPoint {
            location,
            separation: -best.overlap,
        }],
    })
}

/// Generate a convex-convex manifold using separating-axis face clipping.
pub(crate) fn convex_convex_contact(
    hull_a: &FConvexHull,
    pose_a: &FTransform,
    hull_b: &FConvexHull,
    pose_b: &FTransform,
) -> Option<FManifold> {
    let a = FConvexWorld::new(hull_a, pose_a);
    let b = FConvexWorld::new(hull_b, pose_b);
    let center_offset = subtract(b.center, a.center);
    let mut best: Option<FAxisBest> = None;
    for index in 0..a.normals.len() {
        let source =
            (dot(center_offset, a.normals[index]) >= 0.).then_some(FContactSource::FaceA(index));
        if !consider_axis(&a, &b, a.normals[index], source, center_offset, &mut best) {
            return None;
        }
    }
    for index in 0..b.normals.len() {
        let source =
            (dot(center_offset, b.normals[index]) <= 0.).then_some(FContactSource::FaceB(index));
        if !consider_axis(&a, &b, b.normals[index], source, center_offset, &mut best) {
            return None;
        }
    }
    for &edge_a in hull_a.edges() {
        let direction_a = subtract(a.vertices[edge_a.1], a.vertices[edge_a.0]);
        for &edge_b in hull_b.edges() {
            let direction_b = subtract(b.vertices[edge_b.1], b.vertices[edge_b.0]);
            let candidate = cross(direction_a, direction_b);
            let length = magnitude(candidate);
            if length <= 1e-10 {
                continue;
            }
            let axis = candidate.map(|value| value / length);
            if !consider_axis(
                &a,
                &b,
                axis,
                Some(FContactSource::Edge(edge_a, edge_b)),
                center_offset,
                &mut best,
            ) {
                return None;
            }
        }
    }
    let best = best?;
    match best.source {
        FContactSource::FaceA(index) => face_manifold(&a, index, &b, true, best.axis),
        FContactSource::FaceB(index) => face_manifold(&b, index, &a, false, best.axis),
        FContactSource::Edge(edge_a, edge_b) => edge_manifold(&a, &b, edge_a, edge_b, &best),
    }
}

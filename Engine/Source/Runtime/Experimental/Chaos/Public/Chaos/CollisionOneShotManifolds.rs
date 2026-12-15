use ue_core::transform::{FTransform, FVector};

use crate::convex_contact::{self, inverse_transform_point, transform_point};
use crate::{FAABB3, FCapsule, FConvexHull};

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

/// Return a unit vector perpendicular to the supplied unit axis.
fn perpendicular_axis(axis: FVector) -> FVector {
    let reference = if axis[0].abs() < 0.9 {
        [1., 0., 0.]
    } else {
        [0., 1., 0.]
    };
    let candidate = cross(axis, reference);
    let length = magnitude(candidate);
    if length <= 1e-10 {
        [1., 0., 0.]
    } else {
        candidate.map(|value| value / length)
    }
}

/// Validate that a pose can transform rigid shape geometry.
fn validate_pose(pose: &FTransform, label: &str) -> Result<(), String> {
    if !pose.translation.iter().all(|value| value.is_finite())
        || !pose.rotation.0.iter().all(|value| value.is_finite())
        || !pose.scale.iter().all(|value| value.is_finite())
    {
        return Err(format!("Invalid {label} shape pose"));
    }
    if pose.scale.iter().any(|value| (*value - 1.).abs() > 1e-6) {
        return Err(format!("Scaled {label} shape pose is unsupported"));
    }
    Ok(())
}

/// Single collision shape with geometry centered on its local origin.
#[derive(Clone, Debug)]
pub enum FCollisionShape {
    Sphere { radius: f64 },
    Box { extent: FVector },
    Capsule(FCapsule),
    Convex(FConvexHull),
}

impl FCollisionShape {
    /// Construct a validated sphere shape.
    pub fn sphere(radius: f64) -> Result<Self, String> {
        let shape = Self::Sphere { radius };
        shape
            .validate()
            .map_err(|error| format!("Failed to create sphere shape: {error}"))?;
        Ok(shape)
    }

    /// Construct a validated box shape from half extents.
    pub fn box_shape(extent: FVector) -> Result<Self, String> {
        let shape = Self::Box { extent };
        shape
            .validate()
            .map_err(|error| format!("Failed to create box shape: {error}"))?;
        Ok(shape)
    }

    /// Construct a validated vertical capsule shape.
    pub fn capsule(radius: f64, half_height: f64) -> Result<Self, String> {
        let capsule = FCapsule::new(radius, half_height)
            .map_err(|error| format!("Failed to create capsule shape: {error}"))?;
        Ok(Self::Capsule(capsule))
    }

    /// Construct a hull shape from an already validated convex hull.
    pub fn convex(hull: FConvexHull) -> Self {
        Self::Convex(hull)
    }

    /// Validate the dimensions stored inside the shape.
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Sphere { radius } => {
                if !radius.is_finite() || *radius <= 0. {
                    Err(format!("Invalid sphere radius {radius}"))
                } else {
                    Ok(())
                }
            }
            Self::Box { extent } => {
                if extent
                    .iter()
                    .any(|value| !value.is_finite() || *value <= 0.)
                {
                    Err(format!("Invalid box half extents {extent:?}"))
                } else {
                    Ok(())
                }
            }
            Self::Capsule(capsule) => {
                if capsule.is_valid() {
                    Ok(())
                } else {
                    Err(format!(
                        "Invalid capsule radius {} or half height {}",
                        capsule.radius, capsule.half_height
                    ))
                }
            }
            Self::Convex(hull) => {
                if hull.points().len() < 4 || hull.faces().len() < 4 {
                    Err("Convex hull is missing vertices or faces".into())
                } else {
                    Ok(())
                }
            }
        }
    }

    /// Select a support point in local shape space.
    fn support_local(&self, direction: FVector) -> Option<FVector> {
        match self {
            Self::Sphere { radius } => {
                let length = magnitude(direction);
                if !length.is_finite() || length <= f64::EPSILON {
                    return None;
                }
                Some(direction.map(|value| value / length * radius))
            }
            Self::Box { extent } => {
                if !direction.iter().all(|value| value.is_finite()) {
                    return None;
                }
                Some(std::array::from_fn(|axis| {
                    if direction[axis] >= 0. {
                        extent[axis]
                    } else {
                        -extent[axis]
                    }
                }))
            }
            Self::Capsule(capsule) => capsule.support(direction),
            Self::Convex(hull) => hull.support(direction),
        }
    }

    /// Select a world-space support point under a rigid pose.
    pub fn support(&self, pose: &FTransform, direction: FVector) -> Option<FVector> {
        let local_direction = pose.rotation.inverse().rotate(direction);
        let local = self.support_local(local_direction)?;
        Some(transform_point(pose, local))
    }

    /// Compute the tight world-space axis-aligned bounds under a rigid pose.
    pub fn world_bounds(&self, pose: &FTransform) -> Option<FAABB3> {
        let mut bounds = FAABB3::empty();
        for axis in 0..3 {
            let mut direction = [0.; 3];
            direction[axis] = 1.;
            let positive = self.support(pose, direction)?;
            let negative = self.support(pose, direction.map(|value| -value))?;
            bounds.min[axis] = negative[axis];
            bounds.max[axis] = positive[axis];
        }
        Some(bounds)
    }

    /// Compute the local axis-aligned bounds of the shape.
    pub fn local_bounds(&self) -> FAABB3 {
        match self {
            Self::Sphere { radius } => FAABB3::new([-radius; 3], [*radius; 3]),
            Self::Box { extent } => FAABB3::new(extent.map(|value| -value), *extent),
            Self::Capsule(capsule) => capsule.aabb(),
            Self::Convex(hull) => hull.bounds(),
        }
    }

    /// Compute the enclosed volume of the shape.
    pub fn volume(&self) -> f64 {
        match self {
            Self::Sphere { radius } => 4. / 3. * std::f64::consts::PI * radius.powi(3),
            Self::Box { extent } => 8. * extent[0] * extent[1] * extent[2],
            Self::Capsule(capsule) => capsule.volume(),
            Self::Convex(hull) => hull.volume(),
        }
    }

    /// Compute the inertia tensor around the local shape center.
    pub fn inertia_tensor(&self, mass: f64) -> Result<[[f64; 3]; 3], String> {
        if !mass.is_finite() || mass <= 0. {
            return Err(format!("Invalid rigid body mass {mass}"));
        }
        match self {
            Self::Sphere { radius } => {
                let factor = 0.4 * mass * radius * radius;
                Ok([[factor, 0., 0.], [0., factor, 0.], [0., 0., factor]])
            }
            Self::Box { extent } => {
                let factor = mass / 3.;
                let xx = factor * (extent[1] * extent[1] + extent[2] * extent[2]);
                let yy = factor * (extent[0] * extent[0] + extent[2] * extent[2]);
                let zz = factor * (extent[0] * extent[0] + extent[1] * extent[1]);
                Ok([[xx, 0., 0.], [0., yy, 0.], [0., 0., zz]])
            }
            Self::Capsule(capsule) => Ok(capsule.inertia_tensor(mass)),
            Self::Convex(hull) => hull
                .mass_properties(mass)
                .map(|(_, inertia)| inertia)
                .ok_or_else(|| "Convex hull has zero volume".into()),
        }
    }
}

/// Contact point shared by a collision manifold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FContactPoint {
    pub location: FVector,
    pub separation: f64,
}

/// Collision manifold with a normal from shape A to shape B.
#[derive(Clone, Debug)]
pub struct FManifold {
    pub normal: FVector,
    pub points: Vec<FContactPoint>,
}

impl FManifold {
    /// Return the contact point with the deepest penetration.
    pub fn deepest(&self) -> Option<&FContactPoint> {
        self.points
            .iter()
            .min_by(|left, right| left.separation.total_cmp(&right.separation))
    }

    /// Compute the largest penetration depth in the manifold.
    pub fn penetration(&self) -> f64 {
        self.points
            .iter()
            .map(|point| (-point.separation).max(0.))
            .fold(0., f64::max)
    }
}

/// Negate a manifold normal when swapping the two colliding shapes.
fn flip_option(manifold: Option<FManifold>) -> Option<FManifold> {
    manifold.map(|mut manifold| {
        manifold.normal = manifold.normal.map(|value| -value);
        manifold
    })
}

/// Append one contact point unless a matching location already exists.
fn push_contact_point(points: &mut Vec<FContactPoint>, candidate: FContactPoint) {
    if points.len() >= 8 {
        return;
    }
    let duplicate = points.iter().any(|existing| {
        let offset = subtract(existing.location, candidate.location);
        dot(offset, offset) <= 1e-12
    });
    if !duplicate {
        points.push(candidate);
    }
}

/// Build a single contact point between two spheres.
fn sphere_sphere_contact(
    center_a: FVector,
    radius_a: f64,
    center_b: FVector,
    radius_b: f64,
) -> Option<(FVector, FContactPoint)> {
    let delta = subtract(center_b, center_a);
    let distance = magnitude(delta);
    let total = radius_a + radius_b;
    if distance > total {
        return None;
    }
    let normal = if distance > 1e-12 {
        delta.map(|value| value / distance)
    } else {
        [1., 0., 0.]
    };
    let location = std::array::from_fn(|axis| {
        (center_a[axis] + normal[axis] * radius_a + center_b[axis] - normal[axis] * radius_b) * 0.5
    });
    Some((
        normal,
        FContactPoint {
            location,
            separation: distance - total,
        },
    ))
}

/// Build a contact point between a sphere and an oriented box.
fn sphere_box_contact(
    center: FVector,
    radius: f64,
    box_pose: &FTransform,
    extent: FVector,
) -> Option<(FVector, FContactPoint)> {
    let local = inverse_transform_point(box_pose, center);
    let clamped: FVector =
        std::array::from_fn(|axis| local[axis].clamp(-extent[axis], extent[axis]));
    let offset = subtract(local, clamped);
    let distance = magnitude(offset);
    if distance > 1e-10 {
        if distance > radius {
            return None;
        }
        let normal_local = offset.map(|value| -value / distance);
        let separation = distance - radius;
        let surface: FVector =
            std::array::from_fn(|axis| local[axis] + normal_local[axis] * radius);
        let location_local: FVector =
            std::array::from_fn(|axis| (surface[axis] + clamped[axis]) * 0.5);
        return Some((
            box_pose.rotation.rotate(normal_local),
            FContactPoint {
                location: transform_point(box_pose, location_local),
                separation,
            },
        ));
    }
    let mut axis = 0;
    let mut depth = f64::INFINITY;
    let mut outward = 1.;
    for candidate in 0..3 {
        let to_min = local[candidate] + extent[candidate];
        let to_max = extent[candidate] - local[candidate];
        let (distance_to_face, direction) = if to_min < to_max {
            (to_min, -1.)
        } else {
            (to_max, 1.)
        };
        if distance_to_face < depth {
            depth = distance_to_face;
            axis = candidate;
            outward = direction;
        }
    }
    let mut normal_local = [0.; 3];
    normal_local[axis] = -outward;
    let mut surface_local = local;
    surface_local[axis] += outward * depth;
    Some((
        box_pose.rotation.rotate(normal_local),
        FContactPoint {
            location: transform_point(box_pose, surface_local),
            separation: -(radius + depth),
        },
    ))
}

/// Build a contact point between a sphere and a capsule.
fn sphere_capsule_contact(
    center: FVector,
    radius: f64,
    capsule: &FCapsule,
    capsule_pose: &FTransform,
) -> Option<(FVector, FContactPoint)> {
    let local_center = inverse_transform_point(capsule_pose, center);
    let local_closest = capsule.closest_point_on_segment(local_center);
    let closest = transform_point(capsule_pose, local_closest);
    let delta = subtract(closest, center);
    let distance = magnitude(delta);
    let total = radius + capsule.radius;
    if distance > total {
        return None;
    }
    let normal = if distance > 1e-12 {
        delta.map(|value| value / distance)
    } else {
        capsule_pose.rotation.rotate([1., 0., 0.])
    };
    let location = std::array::from_fn(|axis| {
        (center[axis] + normal[axis] * radius + closest[axis] - normal[axis] * capsule.radius) * 0.5
    });
    Some((
        normal,
        FContactPoint {
            location,
            separation: distance - total,
        },
    ))
}

/// Build a manifold between two capsules.
fn capsule_capsule_contact(
    capsule_a: &FCapsule,
    pose_a: &FTransform,
    capsule_b: &FCapsule,
    pose_b: &FTransform,
) -> Option<FManifold> {
    let axis_a = capsule_a.axis_half_length();
    let axis_b = capsule_b.axis_half_length();
    let start_a = transform_point(pose_a, [0., 0., -axis_a]);
    let end_a = transform_point(pose_a, [0., 0., axis_a]);
    let start_b = transform_point(pose_b, [0., 0., -axis_b]);
    let end_b = transform_point(pose_b, [0., 0., axis_b]);
    let (point_a, point_b) =
        convex_contact::closest_points_segments(start_a, end_a, start_b, end_b);
    let delta = subtract(point_b, point_a);
    let distance = magnitude(delta);
    let total = capsule_a.radius + capsule_b.radius;
    if distance > total {
        return None;
    }
    let normal = if distance > 1e-12 {
        delta.map(|value| value / distance)
    } else {
        let direction = pose_a.rotation.rotate([0., 0., 1.]);
        let length = magnitude(direction);
        perpendicular_axis(if length > 1e-12 {
            direction.map(|value| value / length)
        } else {
            [0., 0., 1.]
        })
    };
    let location = std::array::from_fn(|axis| {
        (point_a[axis] + normal[axis] * capsule_a.radius + point_b[axis]
            - normal[axis] * capsule_b.radius)
            * 0.5
    });
    Some(FManifold {
        normal,
        points: vec![FContactPoint {
            location,
            separation: distance - total,
        }],
    })
}

/// Build a manifold between a capsule and a convex hull.
fn capsule_convex_contact(
    capsule: &FCapsule,
    capsule_pose: &FTransform,
    hull: &FConvexHull,
    hull_pose: &FTransform,
) -> Option<FManifold> {
    let axis = capsule.axis_half_length();
    let start = transform_point(capsule_pose, [0., 0., -axis]);
    let end = transform_point(capsule_pose, [0., 0., axis]);
    let distance_at = |parameter: f64| -> Option<f64> {
        let point: FVector =
            std::array::from_fn(|index| start[index] + (end[index] - start[index]) * parameter);
        convex_contact::closest_point_on_convex(hull, hull_pose, point)
            .map(|result| result.signed_distance)
    };
    let mut low = 0.;
    let mut high = 1.;
    for _ in 0..48 {
        let first = low + (high - low) / 3.;
        let second = high - (high - low) / 3.;
        let first_distance = distance_at(first)?;
        let second_distance = distance_at(second)?;
        if first_distance <= second_distance {
            high = second;
        } else {
            low = first;
        }
    }
    let parameter = (low + high) * 0.5;
    let minimum = distance_at(parameter)?;
    if minimum - capsule.radius > 1e-9 {
        return None;
    }
    let segment_point: FVector =
        std::array::from_fn(|index| start[index] + (end[index] - start[index]) * parameter);
    let (normal, primary) =
        convex_contact::sphere_convex_contact(segment_point, capsule.radius, hull, hull_pose)?;
    let mut points = vec![primary];
    for point in [start, end] {
        if let Some((endpoint_normal, contact)) =
            convex_contact::sphere_convex_contact(point, capsule.radius, hull, hull_pose)
            && dot(normal, endpoint_normal) > 0.9
        {
            push_contact_point(&mut points, contact);
        }
    }
    Some(FManifold { normal, points })
}

/// Generate one collision manifold for a pair of shapes and rigid poses.
pub fn collide(
    shape_a: &FCollisionShape,
    pose_a: &FTransform,
    shape_b: &FCollisionShape,
    pose_b: &FTransform,
) -> Result<Option<FManifold>, String> {
    shape_a
        .validate()
        .map_err(|error| format!("Invalid collision shape A: {error}"))?;
    shape_b
        .validate()
        .map_err(|error| format!("Invalid collision shape B: {error}"))?;
    validate_pose(pose_a, "A")?;
    validate_pose(pose_b, "B")?;
    let result = match (shape_a, shape_b) {
        (
            FCollisionShape::Sphere { radius: radius_a },
            FCollisionShape::Sphere { radius: radius_b },
        ) => sphere_sphere_contact(pose_a.translation, *radius_a, pose_b.translation, *radius_b)
            .map(|(normal, point)| FManifold {
                normal,
                points: vec![point],
            }),
        (FCollisionShape::Sphere { radius }, FCollisionShape::Box { extent }) => {
            sphere_box_contact(pose_a.translation, *radius, pose_b, *extent).map(
                |(normal, point)| FManifold {
                    normal,
                    points: vec![point],
                },
            )
        }
        (FCollisionShape::Box { extent }, FCollisionShape::Sphere { radius }) => flip_option(
            sphere_box_contact(pose_b.translation, *radius, pose_a, *extent).map(
                |(normal, point)| FManifold {
                    normal,
                    points: vec![point],
                },
            ),
        ),
        (FCollisionShape::Sphere { radius }, FCollisionShape::Capsule(capsule)) => {
            sphere_capsule_contact(pose_a.translation, *radius, capsule, pose_b).map(
                |(normal, point)| FManifold {
                    normal,
                    points: vec![point],
                },
            )
        }
        (FCollisionShape::Capsule(capsule), FCollisionShape::Sphere { radius }) => flip_option(
            sphere_capsule_contact(pose_b.translation, *radius, capsule, pose_a).map(
                |(normal, point)| FManifold {
                    normal,
                    points: vec![point],
                },
            ),
        ),
        (FCollisionShape::Sphere { radius }, FCollisionShape::Convex(hull)) => {
            convex_contact::sphere_convex_contact(pose_a.translation, *radius, hull, pose_b).map(
                |(normal, point)| FManifold {
                    normal,
                    points: vec![point],
                },
            )
        }
        (FCollisionShape::Convex(hull), FCollisionShape::Sphere { radius }) => flip_option(
            convex_contact::sphere_convex_contact(pose_b.translation, *radius, hull, pose_a).map(
                |(normal, point)| FManifold {
                    normal,
                    points: vec![point],
                },
            ),
        ),
        (FCollisionShape::Capsule(capsule_a), FCollisionShape::Capsule(capsule_b)) => {
            capsule_capsule_contact(capsule_a, pose_a, capsule_b, pose_b)
        }
        (FCollisionShape::Capsule(capsule), FCollisionShape::Box { extent }) => {
            let hull = FConvexHull::from_box(*extent)
                .map_err(|error| format!("Failed to hull box for capsule contact: {error}"))?;
            capsule_convex_contact(capsule, pose_a, &hull, pose_b)
        }
        (FCollisionShape::Box { extent }, FCollisionShape::Capsule(capsule)) => {
            let hull = FConvexHull::from_box(*extent)
                .map_err(|error| format!("Failed to hull box for capsule contact: {error}"))?;
            flip_option(capsule_convex_contact(capsule, pose_b, &hull, pose_a))
        }
        (FCollisionShape::Capsule(capsule), FCollisionShape::Convex(hull)) => {
            capsule_convex_contact(capsule, pose_a, hull, pose_b)
        }
        (FCollisionShape::Convex(hull), FCollisionShape::Capsule(capsule)) => {
            flip_option(capsule_convex_contact(capsule, pose_b, hull, pose_a))
        }
        (FCollisionShape::Box { extent: extent_a }, FCollisionShape::Box { extent: extent_b }) => {
            let hull_a = FConvexHull::from_box(*extent_a)
                .map_err(|error| format!("Failed to hull box A: {error}"))?;
            let hull_b = FConvexHull::from_box(*extent_b)
                .map_err(|error| format!("Failed to hull box B: {error}"))?;
            convex_contact::convex_convex_contact(&hull_a, pose_a, &hull_b, pose_b)
        }
        (FCollisionShape::Box { extent }, FCollisionShape::Convex(hull)) => {
            let hull_a = FConvexHull::from_box(*extent)
                .map_err(|error| format!("Failed to hull box A: {error}"))?;
            convex_contact::convex_convex_contact(&hull_a, pose_a, hull, pose_b)
        }
        (FCollisionShape::Convex(hull), FCollisionShape::Box { extent }) => {
            let hull_b = FConvexHull::from_box(*extent)
                .map_err(|error| format!("Failed to hull box B: {error}"))?;
            convex_contact::convex_convex_contact(hull, pose_a, &hull_b, pose_b)
        }
        (FCollisionShape::Convex(hull_a), FCollisionShape::Convex(hull_b)) => {
            convex_contact::convex_convex_contact(hull_a, pose_a, hull_b, pose_b)
        }
    };
    Ok(result)
}

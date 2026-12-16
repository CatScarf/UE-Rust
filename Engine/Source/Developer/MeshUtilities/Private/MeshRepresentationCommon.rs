use geometry_core::TMeshAABBTree3;
use std::array::from_fn;

pub(super) type Vector = [f32; 3];
pub(super) type Face = [Vector; 3];

/// Subtract two positions before evaluating edge functions.
fn subtract(a: Vector, b: Vector) -> Vector {
    from_fn(|i| a[i] - b[i])
}

/// Form the oriented area vector.
fn cross([x, y, z]: Vector, [u, v, w]: Vector) -> Vector {
    [y * w - z * v, z * u - x * w, x * v - y * u]
}

/// Project one direction onto another.
pub(super) fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) struct FEmbreeScene<'a> {
    tree: TMeshAABBTree3,
    faces: &'a [Face],
    normals: Vec<Vector>,
    two_sided: &'a [bool],
    pub mostly_two_sided: bool,
}

pub(super) struct FEmbreeRay {
    pub distance: f32,
    pub prim_id: usize,
    pub normal: Vector,
    pub two_sided: bool,
}

impl<'a> FEmbreeScene<'a> {
    /// Prepare the geometry query backend with UE winding and original primitive IDs.
    pub fn new(faces: &'a [Face], two_sided: &'a [bool]) -> Self {
        let normals = faces
            .iter()
            .map(|&[a, b, c]| {
                let ng = cross(subtract(c, a), subtract(b, a));
                let squared = dot(ng, ng);
                if squared < 1e-8 {
                    return [0.; 3];
                }
                let scale = squared.sqrt().recip();
                ng.map(|v| v * scale)
            })
            .collect();
        let count = two_sided.iter().filter(|&&value| value).count();
        Self {
            tree: TMeshAABBTree3::build(faces),
            faces,
            normals,
            two_sided,
            mostly_two_sided: count * 4 >= faces.len(),
        }
    }

    /// Query the nearest accepted primitive, skipping the preceding intersection.
    pub fn trace(
        &self,
        origin: Vector,
        direction: Vector,
        near: f32,
        skip: usize,
    ) -> Option<FEmbreeRay> {
        self.trace_range(origin, direction, near, f32::MAX, skip)
    }

    /// Bound traversal by a finite segment for signed-distance classification.
    pub fn trace_range(
        &self,
        origin: Vector,
        direction: Vector,
        near: f32,
        far: f32,
        skip: usize,
    ) -> Option<FEmbreeRay> {
        let (prim_id, distance) =
            self.tree
                .find_nearest_hit_triangle(origin, direction, far, |id| {
                    if id == skip || self.normals[id] == [0.; 3] {
                        return None;
                    }
                    let [a, b, c] = self.faces[id].map(|p| subtract(p, origin));
                    let ab = subtract(b, a);
                    let bc = subtract(c, b);
                    let ca = subtract(a, c);
                    let edge = |e, p: Vector, q: Vector| {
                        dot(direction, cross(e, from_fn(|i| p[i] + q[i])))
                    };
                    let u = edge(bc, b, c);
                    let v = edge(ca, c, a);
                    let w = edge(ab, a, b);
                    let tolerance = f32::EPSILON * (u + v + w).abs();
                    if u.min(v).min(w) < -tolerance && u.max(v).max(w) > tolerance {
                        return None;
                    }
                    let n = cross(ab, bc);
                    let denominator = dot(n, direction);
                    if denominator == 0. {
                        return None;
                    }
                    let t = dot(n, a) / denominator;
                    (t >= near).then_some(t)
                })?;
        Some(FEmbreeRay {
            prim_id,
            distance,
            normal: self.normals[prim_id],
            two_sided: self.two_sided.get(prim_id).copied().unwrap_or(false),
        })
    }

    /// Evaluate point distances only for nondegenerate triangles inside the shrinking radius.
    pub fn point_query(
        &self,
        point: Vector,
        radius: f32,
        distance: impl Fn(Face) -> f32,
    ) -> Option<f32> {
        let limit = radius * radius;
        self.tree
            .find_nearest_triangle(point, limit.next_up(), |id| {
                (self.normals[id] != [0.; 3]).then(|| distance(self.faces[id]))
            })
            .map(|(_, squared)| squared.sqrt())
    }
    /// Exclude translucent sections after computing the sidedness ratio over the whole asset.
    pub fn retain_distance_field_triangles(&mut self, opaque: &[bool]) -> bool {
        for (normal, &enabled) in self.normals.iter_mut().zip(opaque) {
            if !enabled {
                *normal = [0.; 3];
            }
        }
        self.normals.iter().any(|n| *n != [0.; 3])
    }
}

/// Map square strata to a concentric disk and then the upper hemisphere.
fn uniform_sample_hemisphere(u: f32, v: f32) -> Vector {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
    let x = 2. * f64::from(u) - 1.;
    let y = 2. * f64::from(v) - 1.;
    if x == 0. && y == 0. {
        return [0.; 3];
    }
    let (radius, theta) = if x.abs() > y.abs() {
        (x as f32, (f64::from(FRAC_PI_4) * (y / x)) as f32)
    } else {
        (
            y as f32,
            (f64::from(FRAC_PI_2) - f64::from(FRAC_PI_4) * (x / y)) as f32,
        )
    };
    let r2 = radius * radius;
    let scale = (2. - r2).sqrt();
    [
        radius * theta.cos() * scale,
        radius * theta.sin() * scale,
        1. - r2,
    ]
}

/// Emit complete square strata in X-major order using the supplied random stream.
pub(super) fn generate_stratified_uniform_hemisphere_samples(
    count: usize,
    mut fraction: impl FnMut() -> f32,
) -> Vec<Vector> {
    let dim = (count as f32).sqrt() as usize;
    let mut samples = Vec::with_capacity(dim * dim);
    for x in 0..dim {
        for y in 0..dim {
            let u = (x as f32 + fraction()) / dim as f32;
            let v = (y as f32 + fraction()) / dim as f32;
            samples.push(uniform_sample_hemisphere(u, v));
        }
    }
    samples
}

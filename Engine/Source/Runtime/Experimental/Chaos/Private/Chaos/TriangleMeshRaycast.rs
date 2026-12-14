use super::{FHit, FTriangleMeshImplicitObject};

type Vector = [f64; 3];

/// Subtract points after widening the mesh coordinates.
fn difference(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Compute a projected edge length.
fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Return the oriented area vector of a triangle.
fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Intersect a finite ray with both sides of a triangle using signed barycentric coordinates.
fn intersect(face: [[f32; 3]; 3], start: Vector, dir: Vector, length: f64) -> Option<FHit> {
    let [a, b, c] = face.map(|p| p.map(f64::from));
    let u = difference(b, a);
    let v = difference(c, a);
    let area = cross(u, v);
    let norm = dot(area, area).sqrt();
    let projection = dot(area, dir);
    if !norm.is_finite() || projection.abs() <= norm * f64::EPSILON {
        return None;
    }
    let relative = difference(start, a);
    let edge = cross(dir, relative);
    let s = dot(edge, v) / projection;
    let t = -dot(edge, u) / projection;
    if s < 0. || t < 0. || s + t > 1. {
        return None;
    }
    let distance = -dot(relative, area) / projection;
    if !(0.0..=length).contains(&distance) {
        return None;
    }
    let normal = area.map(|value| -projection.signum() * value / norm);
    Some(FHit {
        distance,
        normal,
        impact_normal: normal,
    })
}

impl FTriangleMeshImplicitObject<'_> {
    /// Traverse the existing bounds hierarchy without building a second table of render triangles.
    pub fn raycast_filtered(
        &self,
        start: Vector,
        direction: Vector,
        length: f64,
        accept: impl Fn(usize) -> bool,
    ) -> Option<(usize, FHit)> {
        let magnitude = dot(direction, direction).sqrt();
        if !magnitude.is_finite()
            || magnitude == 0.
            || !length.is_finite()
            || length < 0.
            || !start.iter().all(|v| v.is_finite())
        {
            return None;
        }
        let dir = direction.map(|v| v / magnitude);
        let mut nearest = None;
        self.tree.find_nearest_hit_triangle(
            start.map(|v| v as f32),
            dir.map(|v| v as f32),
            (length as f32).next_up(),
            |index| {
                if !accept(index) {
                    return None;
                }
                let hit = intersect(*self.faces.get(index)?, start, dir, length)?;
                if nearest.is_none_or(|(id, previous): (usize, FHit)| {
                    hit.distance < previous.distance
                        || hit.distance == previous.distance && index < id
                }) {
                    nearest = Some((index, hit));
                }
                Some(hit.distance as f32)
            },
        )?;
        nearest
    }
}

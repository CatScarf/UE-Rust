use super::{FProcMeshSection, FProcMeshVertex, FSlicePlane, FVector, dot};

type Point = [f64; 2];
const TOLERANCE: f64 = 0.01;

/// Return the planar displacement from the first point to the second.
fn delta(a: Point, b: Point) -> Point {
    [b[0] - a[0], b[1] - a[1]]
}

/// Compute the signed double area of a projected triangle.
fn area(a: Point, b: Point, c: Point) -> f64 {
    let [x, y] = delta(a, b);
    let [u, v] = delta(a, c);
    x * v - y * u
}

/// Compare endpoint distances in the local projected coordinate system.
fn squared(a: Point, b: Point) -> f64 {
    let [x, y] = delta(a, b);
    x * x + y * y
}

/// Reject duplicate endpoints and straight runs caused by tessellated source faces.
fn redundant(a: Point, b: Point, c: Point) -> bool {
    let u = delta(a, b);
    let v = delta(b, c);
    let l = squared(a, b).sqrt();
    let r = squared(b, c).sqrt();
    l < TOLERANCE || r < TOLERANCE || (0..2).all(|i| (u[i] / l - v[i] / r).abs() <= TOLERANCE)
}

/// Remove degenerate corners and make all closed rings wind in the same direction.
fn orient(points: &mut Vec<Point>) {
    for i in (0..points.len()).rev() {
        let n = points.len();
        if n < 3 {
            return;
        }
        if redundant(points[(i + n - 1) % n], points[i], points[(i + 1) % n]) {
            points.remove(i);
        }
    }
    let winding: f64 = points
        .windows(2)
        .map(|ab| area(points[0], ab[0], ab[1]))
        .sum();
    if winding < 0. {
        points.reverse()
    }
}

/// Walk the nearest matching endpoints, ignoring open boundaries.
fn contours(mut edges: Vec<[Point; 2]>) -> Vec<Vec<Point>> {
    let mut rings = Vec::new();
    while let Some([start, mut tip]) = edges.pop() {
        let mut points = vec![start];
        while squared(start, tip) >= TOLERANCE * TOLERANCE {
            points.push(tip);
            let mut nearest = None;
            let mut distance = TOLERANCE * TOLERANCE;
            for (index, edge) in edges.iter().enumerate() {
                for (side, &p) in edge.iter().enumerate() {
                    let d = squared(tip, p);
                    if d < distance {
                        nearest = Some((index, side));
                        distance = d;
                    }
                }
            }
            let Some((index, side)) = nearest else { break };
            tip = edges.swap_remove(index)[1 - side];
        }
        if points.len() >= 3 && squared(start, tip) < TOLERANCE * TOLERANCE {
            orient(&mut points);
            if points.len() >= 3 {
                rings.push(points)
            }
        }
    }
    rings
}

/// Test a convex ear against all remaining contour vertices.
fn ear(points: &[Point], ring: &[usize], corners: [usize; 3]) -> bool {
    let [a, b, c] = corners.map(|i| points[i]);
    area(a, b, c) > 0.
        && !ring.iter().any(|&i| {
            if corners.contains(&i) {
                return false;
            }
            let p = points[i];
            area(a, b, p) >= 0. && area(b, c, p) >= 0. && area(c, a, p) >= 0.
        })
}

/// Clip ears until the polygon closes, discarding failed contours atomically.
fn triangulate(points: &[Point]) -> Option<Vec<[usize; 3]>> {
    let mut ring: Vec<_> = (0..points.len()).collect();
    let mut faces = Vec::with_capacity(ring.len() - 2);
    while ring.len() >= 3 {
        let n = ring.len();
        let (slot, face) = (0..n).find_map(|i| {
            let corners = [ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]];
            ear(points, &ring, corners).then_some((i, corners))
        })?;
        faces.push(face);
        ring.remove(slot);
    }
    Some(faces)
}

struct FProjection {
    origin: FVector,
    x: FVector,
    y: FVector,
    z: FVector,
}

impl FProjection {
    /// Choose stable in-plane axes and the point closest to the component origin.
    fn new(plane: &FSlicePlane) -> Self {
        let z = plane.normal;
        let axis = if z[2].abs() > z[0].abs().max(z[1].abs()) {
            0
        } else {
            2
        };
        let length = (1. - z[axis] * z[axis]).sqrt();
        let x = std::array::from_fn(|i| {
            ((if i == axis { 1.0 } else { 0.0 }) - z[i] * z[axis]) / length
        });
        let y = [
            x[1] * z[2] - x[2] * z[1],
            x[2] * z[0] - x[0] * z[2],
            x[0] * z[1] - x[1] * z[0],
        ];
        let distance = dot(plane.origin, z);
        Self {
            origin: z.map(|v| v * distance),
            x,
            y,
            z,
        }
    }

    /// Project a cut endpoint into the tiling basis.
    fn project(&self, p: FVector) -> Point {
        [dot(self.x, p), dot(self.y, p)]
    }

    /// Reconstruct a flat shaded cap vertex with a 64-unit planar texture tile.
    fn vertex(&self, p: Point) -> FProcMeshVertex {
        let mut vertex = FProcMeshVertex {
            position: std::array::from_fn(|i| self.origin[i] + self.x[i] * p[0] + self.y[i] * p[1]),
            normal: self.z.map(|v| -v),
            ..Default::default()
        };
        vertex.tangent.tangent_x = self.x;
        vertex.uv[0] = p.map(|v| v / 64.);
        vertex
    }
}

/// Combine cut edges across material boundaries before constructing cap triangles.
pub(super) fn build(plane: &FSlicePlane, edges: Vec<[FVector; 2]>) -> FProcMeshSection {
    let projection = FProjection::new(plane);
    let segments = edges
        .into_iter()
        .map(|edge| edge.map(|p| projection.project(p)))
        .collect();
    let mut section = FProcMeshSection::default();
    for ring in contours(segments) {
        let Some(faces) = triangulate(&ring) else {
            continue;
        };
        let base = section.vertices.len();
        section
            .vertices
            .extend(ring.into_iter().map(|p| projection.vertex(p)));
        section.triangles.extend(
            faces
                .into_iter()
                .map(|[a, b, c]| [base + a, base + c, base + b]),
        );
    }
    section.refit();
    section
}

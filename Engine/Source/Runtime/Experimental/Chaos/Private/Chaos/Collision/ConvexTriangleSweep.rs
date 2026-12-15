use crate::{FHit, FTriangleMeshImplicitObject};
type Point = [f64; 3];

/// Compute a relative edge or separation vector.
fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Project a point onto a separating axis.
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Compute a candidate normal from two edges.
fn cross([a, b, c]: Point, [x, y, z]: Point) -> Point {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}

/// Normalize an axis, ignoring parallel edges and degenerate triangles.
fn unit(axis: Point) -> Option<Point> {
    let len = dot(axis, axis).sqrt();
    (len > 1e-10 && len.is_finite()).then(|| axis.map(|v| v / len))
}

/// Compute a support interval on an arbitrary normalized axis.
fn project(points: &[Point], axis: Point) -> [f64; 2] {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for &p in points {
        let v = dot(p, axis);
        low = low.min(v);
        high = high.max(v);
    }
    [low, high]
}

/// Skip equivalent directions from coplanar faces and parallel mesh edges.
fn insert(axes: &mut Vec<Point>, axis: Point) {
    if let Some(n) = unit(axis)
        && !axes.iter().any(|&a| dot(a, n).abs() > 1. - 1e-12)
    {
        axes.push(n)
    }
}

struct FInterval {
    entry: f64,
    exit: f64,
    normal: Point,
    direction: Point,
}

impl FInterval {
    /// Intersect the time window in which both projected intervals overlap.
    fn intersect(&mut self, axis: Point, hull: [f64; 2], triangle: &[Point; 3]) -> bool {
        let [low, high] = project(triangle, axis);
        let speed = dot(self.direction, axis);
        let start = low - hull[1];
        let end = high - hull[0];
        if speed.abs() < 1e-12 {
            return start <= 0. && end >= 0.;
        }
        let (enter, exit) = if speed > 0. {
            (start / speed, end / speed)
        } else {
            (end / speed, start / speed)
        };
        if enter > self.entry {
            self.entry = enter;
            self.normal = axis.map(|n| -n * speed.signum());
        }
        self.exit = self.exit.min(exit);
        self.entry <= self.exit && self.exit >= 0.
    }
}

pub struct FConvexSweep<'a> {
    points: &'a [Point],
    axes: Vec<(Point, [f64; 2])>,
    edges: Vec<Point>,
    center: Point,
    extent: Point,
    direction: Point,
}

impl<'a> FConvexSweep<'a> {
    /// Precompute the static support intervals for a translating indexed convex.
    pub fn new(
        points: &'a [Point],
        faces: &[[usize; 3]],
        direction: Point,
    ) -> Result<Self, String> {
        let direction = unit(direction).ok_or("Invalid convex sweep direction")?;
        if points.len() < 4
            || faces.len() < 4
            || !points.iter().flatten().all(|x| (*x as f32).is_finite())
        {
            return Err("Invalid convex sweep geometry".into());
        }
        let mut normals = Vec::new();
        let mut edges = Vec::new();
        for &[a, b, c] in faces {
            if a >= points.len() || b >= points.len() || c >= points.len() {
                return Err("Invalid support face".into());
            }
            let ab = sub(points[b], points[a]);
            let bc = sub(points[c], points[b]);
            let ca = sub(points[a], points[c]);
            insert(&mut normals, cross(ab, bc));
            for edge in [ab, bc, ca] {
                insert(&mut edges, edge)
            }
        }
        if normals.len() < 3 {
            return Err("Degenerate convex sweep".into());
        }
        let mut center = [0.; 3];
        let mut extent = [0.; 3];
        for i in 0..3 {
            let mut axis = [0.; 3];
            axis[i] = 1.;
            let [min, max] = project(points, axis);
            center[i] = (min + max) * 0.5;
            extent[i] = (max - min) * 0.5;
        }
        let axes = normals
            .into_iter()
            .map(|axis| (axis, project(points, axis)))
            .collect();
        Ok(Self {
            points,
            axes,
            edges,
            center,
            extent,
            direction,
        })
    }

    /// Find the first contact along the common translation using swept separating axes.
    fn triangle(&self, triangle: [Point; 3], limit: f64) -> Option<FHit> {
        let [a, b, c] = triangle;
        let edges = [sub(b, a), sub(c, b), sub(a, c)];
        let face = unit(cross(edges[0], edges[1]))?;
        let mut range = FInterval {
            entry: f64::NEG_INFINITY,
            exit: limit,
            direction: self.direction,
            normal: [0.; 3],
        };
        if !range.intersect(face, project(self.points, face), &triangle) {
            return None;
        }
        for &(axis, support) in &self.axes {
            if !range.intersect(axis, support, &triangle) {
                return None;
            }
        }
        for &edge in &self.edges {
            for side in edges {
                if let Some(axis) = unit(cross(edge, side))
                    && !range.intersect(axis, project(self.points, axis), &triangle)
                {
                    return None;
                }
            }
        }
        if range.entry < -1e-6 || range.exit < 0. {
            return None;
        }
        let normal = range.normal;
        let impact_normal = if dot(face, normal) < 0. {
            face.map(|x| -x)
        } else {
            face
        };
        Some(FHit {
            normal,
            impact_normal,
            distance: range.entry.max(0.),
        })
    }

    /// Traverse the triangle hierarchy using the moving hull's exact axis-aligned extent.
    pub fn cast(
        &self,
        mesh: &FTriangleMeshImplicitObject<'_>,
        length: f64,
        accept: impl Fn(usize) -> bool,
    ) -> Option<FHit> {
        self.cast_indexed(mesh, length, accept).map(|(_, hit)| hit)
    }

    /// Retain the winning triangle so callers can resolve the owning component.
    pub fn cast_indexed(
        &self,
        mesh: &FTriangleMeshImplicitObject<'_>,
        length: f64,
        accept: impl Fn(usize) -> bool,
    ) -> Option<(usize, FHit)> {
        if !length.is_finite() || length < 0. {
            return None;
        }
        let mut best = None;
        let mut limit = length;
        mesh.tree.sweep(
            self.center.map(|x| x as f32),
            self.direction.map(|x| x as f32),
            self.extent.map(|x| x as f32),
            length as f32,
            |id| {
                if accept(id)
                    && let Some(face) = mesh.faces.get(id)
                    && let Some(hit) = self.triangle(face.map(|p| p.map(f64::from)), limit)
                    && best.is_none_or(|(_, old)| hit.precedes(old, self.direction))
                {
                    best = Some((id, hit));
                    limit = hit.distance;
                }
                limit as f32
            },
        );
        best
    }
}

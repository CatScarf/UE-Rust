use std::collections::BTreeMap;

type Point = [f64; 3];
type Face = [usize; 3];

/// Form a directed edge between two hull points.
fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Calculate the signed projection of a relative point.
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Compute the normal scaled by twice the face area.
fn normal(a: Point, b: Point, c: Point) -> Point {
    let u = sub(b, a);
    let v = sub(c, a);
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

/// Select an extreme vertex for a line, plane or tetrahedron seed.
fn farthest(points: &[Point], score: impl Fn(Point) -> f64) -> usize {
    (0..points.len())
        .max_by(|&a, &b| score(points[a]).total_cmp(&score(points[b])))
        .unwrap_or(0)
}

struct Plane {
    face: Face,
    axis: Point,
}

impl Plane {
    /// Orient a candidate surface away from a known interior point.
    fn new(mut face: Face, points: &[Point], inside: Point, tolerance: f64) -> Option<Self> {
        let [a, b, c] = face.map(|i| points[i]);
        let n = normal(a, b, c);
        let magnitude = dot(n, n).sqrt();
        if magnitude <= tolerance * tolerance {
            return None;
        }
        let axis = if dot(n, sub(inside, a)) > 0. {
            face.swap(1, 2);
            n.map(|v| -v / magnitude)
        } else {
            n.map(|v| v / magnitude)
        };
        Some(Self { face, axis })
    }

    /// Cancel shared visible edges and retain only the horizon of the removed patch.
    fn horizon(&self, edges: &mut BTreeMap<(usize, usize), (usize, usize)>) {
        let [a, b, c] = self.face;
        for (i, j) in [(a, b), (b, c), (c, a)] {
            let key = (i.min(j), i.max(j));
            if edges.remove(&key).is_none() {
                edges.insert(key, (i, j));
            }
        }
    }
}

/// Reconstruct closed convex faces from legacy unindexed aggregate geometry.
pub fn build(points: &[Point]) -> Result<Vec<Face>, String> {
    if !(4..=16384).contains(&points.len()) || !points.iter().flatten().all(|v| v.is_finite()) {
        return Err(format!(
            "Invalid convex point cloud of {} vertices",
            points.len()
        ));
    }
    let a = farthest(points, |p| -p[0]);
    let b = farthest(points, |p| {
        let d = sub(p, points[a]);
        dot(d, d)
    });
    let c = farthest(points, |p| {
        let n = normal(points[a], points[b], p);
        dot(n, n)
    });
    let n = normal(points[a], points[b], points[c]);
    let d = farthest(points, |p| dot(n, sub(p, points[a])).abs());
    let seed = [a, b, c, d];
    let inside = std::array::from_fn(|i| seed.iter().map(|&j| points[j][i]).sum::<f64>() * 0.25);
    let edge = sub(points[b], points[a]);
    let tolerance = dot(edge, edge).sqrt() * 1e-9;
    if dot(n, sub(points[d], points[a])).abs() <= dot(n, n).sqrt() * tolerance {
        return Err("Degenerate convex seed".into());
    }
    let mut planes = Vec::new();
    for face in [[a, b, c], [c, b, d], [a, c, d], [a, d, b]] {
        planes.push(Plane::new(face, points, inside, tolerance).ok_or("Missing seed face")?);
    }
    let mut edges = BTreeMap::new();
    for (id, &p) in points.iter().enumerate() {
        if seed.contains(&id) {
            continue;
        }
        planes.retain(|plane| {
            if dot(plane.axis, sub(p, points[plane.face[0]])) <= tolerance {
                return true;
            }
            plane.horizon(&mut edges);
            false
        });
        for (i, j) in edges.values().copied() {
            let plane = Plane::new([i, j, id], points, inside, tolerance)
                .ok_or("Invalid convex horizon")?;
            planes.push(plane);
        }
        edges.clear();
    }
    if planes.len() < 4 {
        return Err("Incomplete convex hull".into());
    }
    Ok(planes.into_iter().map(|p| p.face).collect())
}

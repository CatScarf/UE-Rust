use crate::convex::FKConvexElem;
use ue_core::transform::{FTransform, FVector};

pub(crate) struct FCutPlane {
    normal: FVector,
    origin: FVector,
}

impl FCutPlane {
    /// Convert a world cut to a local plane using the inverse component rotation.
    pub(crate) fn new(pose: FTransform, point: FVector, normal: FVector) -> Result<Self, String> {
        let direction = pose.rotation.inverse().rotate(normal);
        let normal: FVector = std::array::from_fn(|i| direction[i] * pose.scale[i]);
        let length = normal[0].hypot(normal[1]).hypot(normal[2]);
        let origin = pose.inverse_position(point);
        if !length.is_finite() || length < 1e-8 || !origin.iter().all(|v| v.is_finite()) {
            return Err("Invalid collision plane".into());
        }
        Ok(Self {
            normal: normal.map(|v| v / length),
            origin,
        })
    }

    /// Measure signed distances using component-local points.
    fn distance(&self, p: FVector) -> f64 {
        (0..3)
            .map(|i| (p[i] - self.origin[i]) * self.normal[i])
            .sum()
    }

    /// Partition every convex independently to retain disconnected simple shapes.
    pub(crate) fn split(
        &self,
        hulls: &[FKConvexElem],
        other: bool,
    ) -> Result<[Vec<FKConvexElem>; 2], String> {
        let mut halves = [Vec::new(), Vec::new()];
        for (index, hull) in hulls.iter().enumerate() {
            let distances: Vec<_> = hull.vertices.iter().map(|&p| self.distance(p)).collect();
            if distances.iter().all(|v| *v >= 0.) {
                halves[0].push(hull.clone());
                continue;
            }
            if distances.iter().all(|v| *v <= 0.) {
                if other {
                    halves[1].push(hull.clone())
                }
                continue;
            }
            let mut points = [Vec::new(), Vec::new()];
            for (&p, &d) in hull.vertices.iter().zip(&distances) {
                if d >= 0. {
                    points[0].push(p)
                }
                if d <= 0. && other {
                    points[1].push(p)
                }
            }
            let mut visited = std::collections::BTreeSet::new();
            for &[a, b, c] in &hull.indices {
                for (i, j) in [(a, b), (b, c), (c, a)] {
                    let da = distances[i];
                    let db = distances[j];
                    if da * db >= 0. || !visited.insert((i.min(j), i.max(j))) {
                        continue;
                    }
                    let alpha = da / (da - db);
                    let p = hull.vertices[i];
                    let q = hull.vertices[j];
                    let cut = std::array::from_fn(|axis| p[axis] + alpha * (q[axis] - p[axis]));
                    points[0].push(cut);
                    if other {
                        points[1].push(cut)
                    }
                }
            }
            for (side, vertices) in points.into_iter().enumerate() {
                if vertices.len() < 4 {
                    continue;
                }
                let indices = chaos::convex_builder::build(&vertices)
                    .map_err(|e| format!("Slice convex {index} half {side}: {e}"))?;
                halves[side].push(FKConvexElem { vertices, indices });
            }
        }
        Ok(halves)
    }
}

impl FKConvexElem {
    /// Sum tetrahedra around an interior point independent of face winding.
    pub fn volume_and_center(&self) -> Result<(f64, FVector), String> {
        if self.vertices.len() < 4 {
            return Err("Missing convex vertices".into());
        }
        let origin: FVector = std::array::from_fn(|i| {
            self.vertices.iter().map(|p| p[i]).sum::<f64>() / self.vertices.len() as f64
        });
        let mut total = 0.;
        let mut moment = [0.; 3];
        for face in &self.indices {
            let mut local = [[0.; 3]; 3];
            for (out, &index) in local.iter_mut().zip(face) {
                let p = self.vertices.get(index).ok_or("Invalid mass triangle")?;
                *out = std::array::from_fn(|i| p[i] - origin[i]);
            }
            let [a, b, c] = local;
            let weight = (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                .abs();
            for i in 0..3 {
                moment[i] += weight * (a[i] + b[i] + c[i])
            }
            total += weight;
        }
        if total <= 0. || !total.is_finite() {
            return Err("Degenerate convex mass".into());
        }
        Ok((
            total / 6.,
            std::array::from_fn(|i| origin[i] + moment[i] / (4. * total)),
        ))
    }
}

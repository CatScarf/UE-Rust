use crate::{FCapsule, FHit};

type V = [f64; 3];

/// Preserve the triangle face normal separately from the capsule's separation direction.
fn contact(distance: f64, normal: V, face: [V; 3]) -> FHit {
    let a = sub(face[1], face[0]);
    let b = sub(face[2], face[0]);
    let n = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let length = dot(n, n).sqrt();
    let impact_normal = if length > 1e-12 {
        n.map(|v| v / length.copysign(dot(n, normal)))
    } else {
        normal
    };
    FHit {
        distance,
        normal,
        impact_normal,
    }
}

/// Project one query vector on another.
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Compute an edge in local query coordinates.
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Translate a point by a scaled direction.
fn advance(p: V, d: V, t: f64) -> V {
    std::array::from_fn(|i| p[i] + d[i] * t)
}

/// Compute the signed volume of a simplex relative to the origin.
fn volume(x: V, y: V, z: V) -> f64 {
    dot(
        x,
        [
            y[1] * z[2] - y[2] * z[1],
            y[2] * z[0] - y[0] * z[2],
            y[0] * z[1] - y[1] * z[0],
        ],
    )
}

#[derive(Default)]
struct Simplex {
    points: [V; 4],
    count: usize,
}

impl Simplex {
    /// Check whether all four barycentric weights at the origin are nonnegative.
    fn encloses_origin(&self) -> bool {
        let [a, b, c, d] = self.points;
        let (u, v, w) = (sub(b, a), sub(c, a), sub(d, a));
        let det = volume(u, v, w);
        if det.abs() <= f64::EPSILON {
            return false;
        }
        let x = -volume(a, v, w) / det;
        let y = -volume(u, a, w) / det;
        let z = -volume(u, v, a) / det;
        x >= 0. && y >= 0. && z >= 0. && x + y + z <= 1.
    }

    /// Reduce the simplex to its closest vertex, edge or triangular face.
    fn reduce(&mut self) -> V {
        if self.count == 4 && self.encloses_origin() {
            return [0.; 3];
        }
        let mut best = self.points[0];
        let mut mask = 1;
        let mut keep = |p: V, bits: usize| {
            if dot(p, p) < dot(best, best) {
                best = p;
                mask = bits
            }
        };
        for (i, &a) in self.points[..self.count].iter().enumerate() {
            keep(a, 1 << i);
            for (j, &b) in self.points[..i].iter().enumerate() {
                let u = sub(b, a);
                let uu = dot(u, u);
                if uu <= f64::MIN_POSITIVE {
                    continue;
                }
                let au = -dot(a, u);
                let edge = (1 << i) | (1 << j);
                if au > 0. && au < uu {
                    keep(advance(a, u, au / uu), edge)
                }
                for (k, &c) in self.points[..j].iter().enumerate() {
                    let v = sub(c, a);
                    let (uv, vv, av) = (dot(u, v), dot(v, v), -dot(a, v));
                    let det = uu * vv - uv * uv;
                    if det <= f64::EPSILON * uu * vv {
                        continue;
                    }
                    let x = (au * vv - av * uv) / det;
                    let y = (av * uu - au * uv) / det;
                    if x > 0. && y > 0. && x + y < 1. {
                        keep(advance(advance(a, u, x), v, y), edge | (1 << k));
                    }
                }
            }
        }
        let mut n = 0;
        for i in 0..self.count {
            if mask & (1 << i) != 0 {
                self.points[n] = self.points[i];
                n += 1
            }
        }
        self.count = n;
        best
    }
}

/// Compute the separating distance from a stationary capsule axis to one triangle.
pub(crate) fn overlap(capsule: FCapsule, origin: V, face: [V; 3]) -> Option<crate::FMTDResult> {
    let axis = capsule.half_height - capsule.radius;
    let mut simplex = Simplex::default();
    let mut closest = sub(origin, face[0]);
    let mut previous = f64::INFINITY;
    for _ in 0..32 {
        let distance = dot(closest, closest).sqrt();
        if distance < 1e-10 {
            let side = sub(origin, face[0]);
            let normal = contact(0., side, face).impact_normal;
            let depth = capsule.radius + axis * normal[2].abs() - dot(side, normal).abs();
            return (depth > 1e-6).then_some(crate::FMTDResult {
                direction: normal,
                distance: depth,
            });
        }
        let direction = closest.map(|v| v / distance);
        let mut vertex = face[0];
        for &candidate in &face[1..] {
            if dot(candidate, direction) > dot(vertex, direction) {
                vertex = candidate
            }
        }
        let mut support = sub(origin, vertex);
        support[2] -= axis.copysign(direction[2]);
        let lower = dot(support, direction);
        if lower >= capsule.radius - 1e-6 {
            return None;
        }
        if distance - lower < 1e-9 || previous - distance < 1e-10 {
            let depth = capsule.radius - distance;
            return (depth > 1e-6).then_some(crate::FMTDResult {
                direction,
                distance: depth,
            });
        }
        previous = distance;
        simplex.points[simplex.count] = support;
        simplex.count += 1;
        closest = simplex.reduce();
    }
    None
}

/// Cast the capsule axis against a triangle with its radius as the separating margin.
pub(crate) fn raycast(
    capsule: FCapsule,
    origin: V,
    dir: V,
    limit: f64,
    face: [V; 3],
) -> Option<FHit> {
    let axis = capsule.half_height - capsule.radius;
    let mut simplex = Simplex::default();
    let mut distance = 0.;
    let mut normal = dir.map(|x| -x);
    let mut point = origin;
    let mut closest = normal;
    let mut previous = f64::INFINITY;
    for _ in 0..32 {
        let length = dot(closest, closest).sqrt();
        if length < 1e-10 {
            return Some(contact(distance, normal, face));
        }
        let v = closest.map(|x| x / length);
        let mut corner = face[0];
        for &other in &face[1..] {
            if dot(other, v) > dot(corner, v) {
                corner = other
            }
        }
        let mut support = sub(point, corner);
        support[2] -= axis.copysign(v[2]);
        let separation = dot(support, v) - capsule.radius;
        if separation > 1e-7 {
            let rate = -dot(dir, v);
            if rate <= 0. {
                return None;
            }
            let step = separation / rate;
            distance += step;
            if distance > limit {
                return None;
            }
            normal = v;
            point = advance(point, dir, step);
            support = advance(support, dir, step);
            for p in &mut simplex.points[..simplex.count] {
                *p = advance(*p, dir, step)
            }
            previous = f64::INFINITY;
        }
        simplex.points[simplex.count] = support;
        simplex.count += 1;
        closest = simplex.reduce();
        let d = dot(closest, closest).sqrt();
        if d <= capsule.radius + 1e-7 || previous - d <= 1e-10 {
            if d > capsule.radius + 1e-6 {
                return None;
            }
            if d > 1e-10 && (distance == 0. || d >= capsule.radius - 1e-6) {
                normal = closest.map(|v| v / d)
            }
            if dot(normal, dir) >= -1e-8 {
                return None;
            }
            return Some(contact(distance, normal, face));
        }
        previous = d;
    }
    None
}

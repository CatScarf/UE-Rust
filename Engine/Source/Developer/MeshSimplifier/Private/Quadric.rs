use nanite_utilities::FLupFactorization;
use std::array::from_fn;

type Vector = [f64; 3];
type Matrix = [Vector; 3];

/// Accumulate the three products in coordinate order.
fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Compute the oriented face area vector in double precision.
fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Add a symmetric outer product to a dense three-axis block.
fn outer_add(block: &mut Matrix, axis: Vector) {
    for (row, a) in block.iter_mut().zip(axis) {
        for (v, b) in row.iter_mut().zip(axis) {
            *v += a * b;
        }
    }
}

/// Accumulate one matrix without changing component precision.
fn add_matrix(lhs: &mut Matrix, rhs: &Matrix) {
    for (row, source) in lhs.iter_mut().zip(rhs) {
        for (v, b) in row.iter_mut().zip(source) {
            *v += b;
        }
    }
}

/// Reject invalid residuals at the single-precision error boundary.
fn cost(q: f64) -> f32 {
    if q.is_finite() && q > 0. {
        q as f32
    } else {
        0.
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct FEdgeQuadric {
    direction: Vector,
    weight: f64,
    matrix: Matrix,
}

impl FEdgeQuadric {
    /// Penalize displacement orthogonal to the boundary line in proportion to its length.
    pub(super) fn new(start: [f32; 3], end: [f32; 3], scale: f32) -> Self {
        let delta = from_fn(|i| f64::from(end[i]) - f64::from(start[i]));
        let length = dot(delta, delta).sqrt();
        if length < f64::from(1e-8f32) {
            return Self::default();
        }
        let direction = delta.map(|v| v / length);
        let weight = length * f64::from(scale);
        let matrix = from_fn(|i| {
            from_fn(|j| {
                let (a, b) = (i.min(j), i.max(j));
                let diagonal = if i == j { weight } else { 0. };
                diagonal - weight * direction[a] * direction[b]
            })
        });
        Self {
            direction,
            weight,
            matrix,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct FQuadric {
    matrix: Matrix,
    linear: Vector,
    constant: f64,
}

impl FQuadric {
    /// Reconstruct the edge offset in the merge pair's local coordinate frame.
    pub(super) fn add_edge(&mut self, edge: &FEdgeQuadric, translation: [f32; 3]) {
        let p = translation.map(f64::from);
        let d = -dot(edge.direction, p);
        let weighted = edge.weight * d;
        add_matrix(&mut self.matrix, &edge.matrix);
        for (i, v) in self.linear.iter_mut().enumerate() {
            *v += edge.weight * -p[i] - weighted * edge.direction[i];
        }
        self.constant += edge.weight * dot(p, p) - weighted * d;
    }

    /// Evaluate the position block before attributing wedge-specific residuals.
    fn value(&self, p: Vector) -> f64 {
        dot(p, self.matrix.map(|row| dot(p, row))) + 2. * dot(p, self.linear) + self.constant
    }

    /// Return the geometric part of a merge cost.
    pub(super) fn evaluate(&self, point: [f32; 3]) -> f32 {
        cost(self.value(point.map(f64::from)))
    }
}

#[derive(Clone, Copy, Default)]
struct FAttributePlane {
    gradient: Vector,
    offset: f64,
}

#[derive(Clone, Default)]
pub(super) struct FQuadricAttr {
    form: FQuadric,
    volume: Vector,
    volume_offset: f64,
    pub(super) area: f64,
    attributes: Vec<FAttributePlane>,
}

impl FQuadricAttr {
    /// Allocate one gradient and offset for each active vertex channel.
    pub(super) fn zero(count: usize) -> Self {
        Self {
            attributes: vec![FAttributePlane::default(); count],
            ..Self::default()
        }
    }

    /// Solve a face-tangent gradient with one residual correction.
    fn gradient(system: Option<&FLupFactorization<3>>, basis: &Matrix, values: [f32; 3]) -> Vector {
        let Some(system) = system else { return [0.; 3] };
        let rhs = [
            f64::from(values[1] - values[0]),
            f64::from(values[2] - values[0]),
            0.,
        ];
        let first = system.solve(rhs);
        let correction = system.solve(from_fn(|i| rhs[i] - dot(first, basis[i])));
        from_fn(|i| first[i] + correction[i])
    }

    /// Build area-weighted position and attribute terms for a source triangle.
    pub(super) fn triangle(points: [[f32; 3]; 3], channels: [&[f32]; 3], weights: &[f32]) -> Self {
        let [a, b, c] = points.map(|v| v.map(f64::from));
        let ab = from_fn(|i| b[i] - a[i]);
        let ac = from_fn(|i| c[i] - a[i]);
        let volume = cross(ac, ab);
        let length = dot(volume, volume).sqrt();
        let area = 0.5 * length;
        let mut result = Self::zero(weights.len());
        if area < 1e-12 {
            return result;
        }
        let normal = volume.map(|v| v / length);
        let basis = [ab, ac, normal];
        let system = FLupFactorization::factor(basis, 1e-12);
        result.area = area;
        result.volume = volume;
        result.volume_offset = -dot(volume, a);
        let distance = -dot(normal, a);
        let form = &mut result.form;
        outer_add(&mut form.matrix, normal);
        form.linear = normal.map(|n| distance * n);
        form.constant = distance * distance;
        for (i, &weight) in weights.iter().enumerate() {
            if weight == 0. {
                continue;
            }
            let values = channels.map(|v| {
                let value = v[i] * weight;
                if value.is_finite() { value } else { 0. }
            });
            let gradient = Self::gradient(system.as_ref(), &basis, values);
            let offset = f64::from(values[0]) - dot(gradient, a);
            outer_add(&mut form.matrix, gradient);
            for (v, g) in form.linear.iter_mut().zip(gradient) {
                *v += offset * g;
            }
            form.constant += offset * offset;
            result.attributes[i] = FAttributePlane {
                gradient: gradient.map(|v| v * area),
                offset: offset * area,
            };
        }
        for entry in form.matrix.iter_mut().flatten() {
            *entry *= area;
        }
        for entry in &mut form.linear {
            *entry *= area;
        }
        form.constant *= area;
        result
    }

    /// Accumulate an incident face relative to the first merge endpoint.
    pub(super) fn add_rebased(
        &mut self,
        face: &Self,
        origin: [f32; 3],
        attributes: &[f32],
        weights: &[f32],
    ) {
        if face.area < 1e-12 {
            return;
        }
        let p = origin.map(f64::from);
        let inv = 1. / face.area;
        let distance = -dot(face.volume, p);
        let half = 0.25 * distance * inv;
        add_matrix(&mut self.form.matrix, &face.form.matrix);
        for (i, v) in self.volume.iter_mut().enumerate() {
            self.form.linear[i] += half * face.volume[i];
            *v += face.volume[i];
        }
        self.form.constant += half * distance;
        self.volume_offset += distance;
        for (i, (&weight, &value)) in weights.iter().zip(attributes).enumerate() {
            if weight == 0. {
                continue;
            }
            let g = face.attributes[i].gradient;
            let d = f64::from(weight * value) - dot(g, p) * inv;
            let weighted = d * face.area;
            let target = &mut self.attributes[i];
            for (j, component) in g.into_iter().enumerate() {
                target.gradient[j] += component;
                self.form.linear[j] += d * component;
            }
            target.offset += weighted;
            self.form.constant += d * weighted;
        }
        self.area += face.area;
    }

    /// Minimize unconstrained attributes or measure the inherited values at a locked endpoint.
    pub(super) fn evaluate(
        &self,
        point: [f32; 3],
        channels: &mut [f32],
        weights: &[f32],
        locked: bool,
    ) -> f32 {
        let p = point.map(f64::from);
        let mut q = self.form.value(p);
        for ((plane, value), &weight) in self.attributes.iter().zip(channels).zip(weights) {
            let projected = dot(p, plane.gradient) + plane.offset;
            if locked {
                let s = f64::from(*value * weight);
                q += s * (self.area * s - 2. * projected);
            } else if weight != 0. {
                let s = projected / self.area;
                *value = (s / f64::from(weight)) as f32;
                q -= projected * s;
            }
        }
        cost(q)
    }
}

#[derive(Default)]
pub(super) struct FQuadricAttrOptimizer {
    matrix: Matrix,
    linear: Vector,
    projected: Matrix,
    offset: Vector,
    volume: Vector,
    volume_offset: f64,
    area: f64,
}

impl FQuadricAttrOptimizer {
    /// Accumulate geometric terms without treating boundary length as triangle area.
    pub(super) fn add_geometry(&mut self, form: &FQuadric) {
        add_matrix(&mut self.matrix, &form.matrix);
        for (v, d) in self.linear.iter_mut().zip(form.linear) {
            *v += d;
        }
    }

    /// Sum the independent attribute blocks of a discontinuous wedge.
    pub(super) fn add_wedge(&mut self, wedge: &FQuadricAttr) {
        if wedge.area < f64::from(1e-8f32) {
            return;
        }
        self.add_geometry(&wedge.form);
        self.area += wedge.area;
        self.volume_offset += wedge.volume_offset;
        for (v, d) in self.volume.iter_mut().zip(wedge.volume) {
            *v += d;
        }
        for plane in &wedge.attributes {
            outer_add(&mut self.projected, plane.gradient);
            for (v, g) in self.offset.iter_mut().zip(plane.gradient) {
                *v += g * plane.offset;
            }
        }
    }

    /// Eliminate vertex attributes to obtain the three position equations.
    fn reduced(&self) -> Option<(Matrix, Vector)> {
        if self.area < 1e-12 {
            return None;
        }
        let inv = 1. / self.area;
        Some((
            from_fn(|i| from_fn(|j| self.matrix[i][j] - self.projected[i][j] * inv)),
            from_fn(|i| self.offset[i] * inv - self.linear[i]),
        ))
    }

    /// Solve the full four-dimensional system with a volume Lagrange multiplier.
    pub(super) fn optimize_volume(&self) -> Option<[f32; 3]> {
        let (m, b) = self.reduced()?;
        let n = self.volume;
        if dot(n, n) <= 1e-12 {
            return None;
        }
        let mut system = [[0.; 4]; 4];
        for (i, row) in m.iter().enumerate() {
            system[i][..3].copy_from_slice(row);
            system[i][3] = n[i];
            system[3][i] = n[i];
        }
        let x = FLupFactorization::factor(system, 1e-12)?.solve_iterate([
            b[0],
            b[1],
            b[2],
            -self.volume_offset,
        ])?;
        Some(from_fn(|i| x[i] as f32))
    }

    /// Solve the unconstrained three-axis system when volume preservation fails.
    pub(super) fn optimize(&self) -> Option<[f32; 3]> {
        let (m, b) = self.reduced()?;
        Some(
            FLupFactorization::factor(m, 1e-12)?
                .solve_iterate(b)?
                .map(|x| x as f32),
        )
    }

    /// Restrict the minimum to the source edge using the volume-aware least squares system.
    pub(super) fn optimize_linear(&self, end: [f32; 3]) -> Option<[f32; 3]> {
        let (m, b) = self.reduced()?;
        let delta = end.map(f64::from);
        let axis = m.map(|row| dot(delta, row));
        let length = dot(axis, axis);
        if length < 1e-16 {
            return None;
        }
        let mut t = dot(axis, b) / length;
        let n = self.volume;
        let yy = dot(n, n);
        if yy > 1e-12 {
            let change = dot(n, delta);
            let xx = length + change * change;
            let xy = dot(axis, n);
            let determinant = xx * yy - xy * xy;
            if determinant.abs() > 1e-16 {
                let rhs = dot(axis, b) - self.volume_offset * change;
                t = (yy * rhs - xy * dot(n, b)) / determinant;
            }
        }
        Some(delta.map(|v| (v * t.clamp(0., 1.)) as f32))
    }
}

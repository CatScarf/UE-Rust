//! 3D uniform Cartesian grid and trilinear interpolation matching UE 6 `TUniformGrid<FReal, 3>`.

use ue_core::transform::FVector;

const SMALL_NUMBER: f64 = 1e-8;

/// Dot product of two 3D vectors.
pub(crate) fn dot3(a: FVector, b: FVector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Cross product of two 3D vectors.
pub(crate) fn cross3(a: FVector, b: FVector) -> FVector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Subtract two 3D vectors component-wise.
pub(crate) fn sub3(a: FVector, b: FVector) -> FVector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Add two 3D vectors component-wise.
pub(crate) fn add3(a: FVector, b: FVector) -> FVector {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Scale a 3D vector by a scalar.
pub(crate) fn scale3(v: FVector, s: f64) -> FVector {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// Euclidean length of a 3D vector.
pub(crate) fn len3(v: FVector) -> f64 {
    dot3(v, v).sqrt()
}

/// Compute the closest point on triangle `(a, b, c)` to query point `p`.
pub(crate) fn closest_point_on_triangle(a: FVector, b: FVector, c: FVector, p: FVector) -> FVector {
    let ab = sub3(b, a);
    let ac = sub3(c, a);
    let ap = sub3(p, a);
    let d1 = dot3(ab, ap);
    let d2 = dot3(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub3(p, b);
    let d3 = dot3(ab, bp);
    let d4 = dot3(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add3(a, scale3(ab, d1 / (d1 - d3)));
    }
    let cp = sub3(p, c);
    let d5 = dot3(ab, cp);
    let d6 = dot3(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add3(a, scale3(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return add3(b, scale3(sub3(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let denom = 1.0 / (va + vb + vc);
    add3(a, add3(scale3(ab, vb * denom), scale3(ac, vc * denom)))
}

/// Test whether segment `[p0, p1]` crosses triangle `(v0, v1, v2)` within tolerance `0.1`.
pub(crate) fn segment_intersects_triangle(
    p0: FVector,
    p1: FVector,
    v0: FVector,
    v1: FVector,
    v2: FVector,
    tri_normal: FVector,
) -> bool {
    let d0 = dot3(sub3(p0, v0), tri_normal);
    let d1 = dot3(sub3(p1, v0), tri_normal);
    if (d0 > 0.0 && d1 > 0.0) || (d0 < 0.0 && d1 < 0.0) {
        return false;
    }
    let denom = d0 - d1;
    let hit = if denom.abs() > SMALL_NUMBER {
        add3(p0, scale3(sub3(p1, p0), (d0 / denom).clamp(0.0, 1.0)))
    } else {
        scale3(add3(p0, p1), 0.5)
    };
    let e0 = sub3(v1, v0);
    let e1 = sub3(v2, v0);
    let ep = sub3(hit, v0);
    let (d00, d01, d11) = (dot3(e0, e0), dot3(e0, e1), dot3(e1, e1));
    let (d20, d21) = (dot3(ep, e0), dot3(ep, e1));
    let det = d00 * d11 - d01 * d01;
    if det.abs() <= SMALL_NUMBER {
        return false;
    }
    let u = (d11 * d20 - d01 * d21) / det;
    let v = (d00 * d21 - d01 * d20) / det;
    u >= -0.1 && v >= -0.1 && (u + v) <= 1.1
}

/// Uniform 3D Cartesian grid matching UE 6 `TUniformGrid<FReal, 3>`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FUniformGrid3 {
    pub min_corner: FVector,
    pub max_corner: FVector,
    pub counts: [usize; 3],
    pub dx: FVector,
}

impl FUniformGrid3 {
    /// Construct a validated uniform 3D grid covering `[min_corner, max_corner]`.
    pub fn new(
        min_corner: FVector,
        max_corner: FVector,
        counts: [usize; 3],
    ) -> Result<Self, String> {
        if counts.iter().any(|&c| c < 2) {
            return Err(format!(
                "Uniform grid requires >= 2 cells per axis, got {counts:?}"
            ));
        }
        let mut dx = [0.0; 3];
        for axis in 0..3 {
            let span = max_corner[axis] - min_corner[axis];
            if !span.is_finite() || span <= 0.0 {
                return Err(format!("Invalid uniform grid bounds on axis {axis}"));
            }
            dx[axis] = span / (counts[axis] as f64);
        }
        Ok(Self {
            min_corner,
            max_corner,
            counts,
            dx,
        })
    }

    /// Return total number of cells `nx * ny * nz`.
    pub fn num_cells(&self) -> usize {
        self.counts[0] * self.counts[1] * self.counts[2]
    }

    /// Convert a 3D cell coordinate `(i, j, k)` into a row-major flat array index.
    pub fn flat_index(&self, i: usize, j: usize, k: usize) -> usize {
        (i * self.counts[1] + j) * self.counts[2] + k
    }

    /// Return the cell-center world position for `(i, j, k)`.
    pub fn location(&self, i: usize, j: usize, k: usize) -> FVector {
        [
            self.min_corner[0] + (i as f64 + 0.5) * self.dx[0],
            self.min_corner[1] + (j as f64 + 0.5) * self.dx[1],
            self.min_corner[2] + (k as f64 + 0.5) * self.dx[2],
        ]
    }

    /// Return the grid node position at integer lattice corner `(i, j, k)`.
    pub fn node(&self, i: usize, j: usize, k: usize) -> FVector {
        [
            self.min_corner[0] + (i as f64) * self.dx[0],
            self.min_corner[1] + (j as f64) * self.dx[1],
            self.min_corner[2] + (k as f64) * self.dx[2],
        ]
    }

    /// Clamp a point to the cell-center domain `[min + 0.5*dx, max - 0.5*dx]`.
    pub fn clamp_minus_half(&self, x: FVector) -> FVector {
        std::array::from_fn(|axis| {
            let lo = self.min_corner[axis] + 0.5 * self.dx[axis];
            let hi = self.max_corner[axis] - 0.5 * self.dx[axis];
            x[axis].clamp(lo, hi)
        })
    }

    /// Convert a point to clamped integer cell coordinates.
    pub fn cell(&self, x: FVector) -> [usize; 3] {
        std::array::from_fn(|axis| {
            let raw = ((x[axis] - self.min_corner[axis]) / self.dx[axis]).floor();
            let clamped = raw.clamp(0.0, (self.counts[axis] - 1) as f64);
            clamped as usize
        })
    }

    /// Return whether point `x` lies inside `[min_corner, max_corner]`.
    pub fn contains(&self, x: FVector) -> bool {
        (0..3).all(|axis| x[axis] >= self.min_corner[axis] && x[axis] <= self.max_corner[axis])
    }

    /// Compute trilinear cell corner indices and fractional weights for a clamped point.
    fn trilinear_coords(&self, x: FVector) -> ([usize; 3], [usize; 3], [f64; 3]) {
        let mut lo = [0usize; 3];
        let mut hi = [0usize; 3];
        let mut alpha = [0.0; 3];
        for axis in 0..3 {
            let u = ((x[axis] - self.min_corner[axis]) / self.dx[axis] - 0.5)
                .clamp(0.0, (self.counts[axis] - 1) as f64);
            let i0 = (u.floor() as usize).min(self.counts[axis] - 1);
            let i1 = (i0 + 1).min(self.counts[axis] - 1);
            lo[axis] = i0;
            hi[axis] = i1;
            alpha[axis] = u - (i0 as f64);
        }
        (lo, hi, alpha)
    }

    /// Trilinearly interpolate a scalar cell-centered grid field at `x`.
    pub fn linearly_interpolate_scalar(&self, data: &[f64], x: FVector) -> f64 {
        let (lo, hi, a) = self.trilinear_coords(x);
        let c000 = data[self.flat_index(lo[0], lo[1], lo[2])];
        let c100 = data[self.flat_index(hi[0], lo[1], lo[2])];
        let c010 = data[self.flat_index(lo[0], hi[1], lo[2])];
        let c110 = data[self.flat_index(hi[0], hi[1], lo[2])];
        let c001 = data[self.flat_index(lo[0], lo[1], hi[2])];
        let c101 = data[self.flat_index(hi[0], lo[1], hi[2])];
        let c011 = data[self.flat_index(lo[0], hi[1], hi[2])];
        let c111 = data[self.flat_index(hi[0], hi[1], hi[2])];

        let c00 = c000 + (c100 - c000) * a[0];
        let c10 = c010 + (c110 - c010) * a[0];
        let c01 = c001 + (c101 - c001) * a[0];
        let c11 = c011 + (c111 - c011) * a[0];
        let c0 = c00 + (c10 - c00) * a[1];
        let c1 = c01 + (c11 - c01) * a[1];
        c0 + (c1 - c0) * a[2]
    }

    /// Trilinearly interpolate a 3D vector cell-centered grid field at `x`.
    pub fn linearly_interpolate_vec3(&self, data: &[FVector], x: FVector) -> FVector {
        let (lo, hi, a) = self.trilinear_coords(x);
        let corners = [
            data[self.flat_index(lo[0], lo[1], lo[2])],
            data[self.flat_index(hi[0], lo[1], lo[2])],
            data[self.flat_index(lo[0], hi[1], lo[2])],
            data[self.flat_index(hi[0], hi[1], lo[2])],
            data[self.flat_index(lo[0], lo[1], hi[2])],
            data[self.flat_index(hi[0], lo[1], hi[2])],
            data[self.flat_index(lo[0], hi[1], hi[2])],
            data[self.flat_index(hi[0], hi[1], hi[2])],
        ];
        std::array::from_fn(|axis| {
            let c00 = corners[0][axis] + (corners[1][axis] - corners[0][axis]) * a[0];
            let c10 = corners[2][axis] + (corners[3][axis] - corners[2][axis]) * a[0];
            let c01 = corners[4][axis] + (corners[5][axis] - corners[4][axis]) * a[0];
            let c11 = corners[6][axis] + (corners[7][axis] - corners[6][axis]) * a[0];
            let c0 = c00 + (c10 - c00) * a[1];
            let c1 = c01 + (c11 - c01) * a[1];
            c0 + (c1 - c0) * a[2]
        })
    }
}

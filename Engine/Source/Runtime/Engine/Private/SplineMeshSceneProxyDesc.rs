use crate::spline_component::{cross, hermite, unit};
use crate::{mesh::FMeshDescription, spline_mesh_component::USplineMeshComponent};
use ue_core::transform::FVector;

struct FSlice {
    center: FVector,
    axes: [FVector; 3],
    scale: FVector,
}

impl FSlice {
    /// Rotate a direction with inverse scaling for normals and direct scaling for tangents.
    fn direction(&self, v: [f32; 3], normal: bool) -> [f32; 3] {
        let axis = std::array::from_fn(|j| {
            (0..3)
                .map(|i| {
                    let scale = self.scale[i];
                    let weight = if normal {
                        if scale.abs() < 1e-8 {
                            0.
                        } else {
                            scale.recip()
                        }
                    } else {
                        scale
                    };
                    self.axes[i][j] * weight * f64::from(v[i])
                })
                .sum()
        });
        unit(axis).map(|x| x as f32)
    }

    /// Remove the forward component before applying the oriented cross section.
    fn position(&self, v: [f32; 3], forward: usize) -> [f32; 3] {
        std::array::from_fn(|j| {
            let mut x = self.center[j];
            for (i, value) in v.iter().enumerate() {
                if i != forward {
                    x += self.axes[i][j] * self.scale[i] * f64::from(*value)
                }
            }
            x as f32
        })
    }
}

pub struct FSplineMeshSceneProxyDesc<'a> {
    spline: &'a USplineMeshComponent,
    axis: usize,
    start: f64,
    span: f64,
    range: [f64; 2],
}

impl<'a> FSplineMeshSceneProxyDesc<'a> {
    /// Normalize source coordinates against the original mesh bounds or custom boundaries.
    pub fn new(spline: &'a USplineMeshComponent, mesh: &FMeshDescription) -> Result<Self, String> {
        let axis = spline.axis.unwrap_or(0);
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in &mesh.positions {
            let x = f64::from(p[axis]);
            lo = lo.min(x);
            hi = hi.max(x);
        }
        if !lo.is_finite() || !hi.is_finite() {
            return Err("Missing spline source bounds".into());
        }
        let [a, b] = spline.boundary.map(|v| v.unwrap_or(0.));
        let (start, span, range) = if (b - a).abs() < 1e-8 {
            (lo, hi - lo, [0., 1.])
        } else {
            (
                a,
                b - a,
                [((lo - a) / (b - a)).max(-4.), ((hi - a) / (b - a)).min(4.)],
            )
        };
        if span.abs() < 1e-8 {
            return Err("Degenerate spline boundary".into());
        }
        Ok(Self {
            spline,
            axis,
            start,
            span,
            range,
        })
    }

    /// Extend past the permitted cubic domain using the endpoint derivative.
    fn centerline(&self, t: f64) -> (FVector, FVector) {
        let p = &self.spline.params;
        let along = [100., 0., 0.];
        let at = if t < self.range[0] {
            self.range[0]
        } else {
            t.min(self.range[1])
        };
        let (v, d) = hermite(
            p.pos[0].unwrap_or([0.; 3]),
            p.tangent[0].unwrap_or(along),
            p.pos[1].unwrap_or(along),
            p.tangent[1].unwrap_or(along),
            at,
        );
        (std::array::from_fn(|i| v[i] + d[i] * (t - at)), unit(d))
    }

    /// Apply unrolled offsets followed by twist and anisotropic scaling in forward-axis order.
    fn slice(&self, distance: f64) -> FSlice {
        let t = (distance - self.start) / self.span;
        let (pos, dir) = self.centerline(t);
        let x = unit(cross(self.spline.up.unwrap_or([0., 0., 1.]), dir));
        let y = unit(cross(dir, x));
        let s = if self.spline.smooth == Some(true) {
            let a = t.clamp(0., 1.);
            a * a * (3. - 2. * a)
        } else {
            t
        };
        let lerp = |a: f64, b: f64| a + (b - a) * s;
        let p = &self.spline.params;
        let [a, b] = p.offset.map(|v| v.unwrap_or([0.; 2]));
        let center =
            std::array::from_fn(|i| pos[i] + lerp(a[0], b[0]) * x[i] + lerp(a[1], b[1]) * y[i]);
        let [a, b] = p.roll.map(|v| v.unwrap_or(0.));
        let (sin, cos) = lerp(a, b).sin_cos();
        let mut axes = [
            dir,
            std::array::from_fn(|i| cos * x[i] - sin * y[i]),
            std::array::from_fn(|i| cos * y[i] + sin * x[i]),
        ];
        let [a, b] = p.scale.map(|v| v.unwrap_or([1.; 2]));
        let mut scale = [1., lerp(a[0], b[0]), lerp(a[1], b[1])];
        axes.rotate_right(self.axis);
        scale.rotate_right(self.axis);
        FSlice {
            center,
            axes,
            scale,
        }
    }

    /// Deform a private copy, preserving shared topology, vertex UVs and material groups.
    pub fn deform(&self, source: &FMeshDescription) -> Result<FMeshDescription, String> {
        let mut mesh = source.clone();
        let slices: Vec<_> = source
            .positions
            .iter()
            .map(|p| self.slice(f64::from(p[self.axis])))
            .collect();
        for (p, slice) in mesh.positions.iter_mut().zip(&slices) {
            *p = slice.position(*p, self.axis);
            if p.iter().any(|v| !v.is_finite()) {
                return Err("Nonfinite deformed position".into());
            }
        }
        for (face, indices) in source.triangles.iter().enumerate() {
            for (corner, &index) in indices.iter().enumerate() {
                let s = slices
                    .get(index)
                    .ok_or_else(|| format!("Spline vertex {index} on face {face}"))?;
                if let Some(normals) = mesh.normals.get_mut(face) {
                    normals[corner] = s.direction(normals[corner], true);
                }
                if let Some(tangents) = mesh.tangents.get_mut(face) {
                    let [x, y, z, w] = tangents[corner];
                    let d = s.direction([x, y, z], false);
                    tangents[corner] = [
                        d[0],
                        d[1],
                        d[2],
                        w * s.scale.iter().product::<f64>().signum() as f32,
                    ]
                }
            }
        }
        Ok(mesh)
    }
}

use super::archive::FArchive;
use std::array;

pub type FVector = [f64; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FQuat(pub [f64; 4]);

impl FQuat {
    /// Validate unit quaternions before using the optimized rotation formula.
    pub fn read(ar: &mut FArchive<'_>) -> Result<Self, String> {
        let q = Self(ar.doubles().map_err(|e| format!("Rotation failed: {e}"))?);
        if (q.0.iter().map(|v| v * v).sum::<f64>() - 1.).abs() > 0.001 {
            return Err(format!("Unnormalized quaternion {:?}", q.0));
        }
        Ok(q)
    }

    /// Interpolate unit quaternions along the shorter arc with a stable near-parallel limit.
    pub fn slerp(self, other: Self, alpha: f64) -> Self {
        let dot = self.0.iter().zip(other.0).map(|(a, b)| a * b).sum::<f64>();
        let cosine = dot.abs().min(1.);
        let (a, b) = if cosine < 0.9999 {
            let angle = cosine.acos();
            let scale = angle.sin().recip();
            (
                ((1. - alpha) * angle).sin() * scale,
                (alpha * angle).sin() * scale,
            )
        } else {
            (1. - alpha, alpha)
        };
        let b = if dot < 0. { -b } else { b };
        let q: [f64; 4] = array::from_fn(|i| self.0[i] * a + other.0[i] * b);
        let norm = q.iter().map(|n| n * n).sum::<f64>().sqrt();
        if norm > 1e-8 {
            Self(q.map(|n| n / norm))
        } else {
            self
        }
    }

    /// Convert Unreal pitch, yaw and roll in degrees to a unit rotation.
    pub fn from_rotator([pitch, yaw, roll]: FVector) -> Self {
        let (s, c) = (yaw.to_radians() * 0.5).sin_cos();
        let (p, q) = (-pitch.to_radians() * 0.5).sin_cos();
        let (r, t) = (-roll.to_radians() * 0.5).sin_cos();
        Self([0., 0., s, c])
            .compose(Self([0., p, 0., q]))
            .compose(Self([r, 0., 0., t]))
    }

    /// Recover pitch, yaw and roll in degrees with zero roll at either pole.
    pub fn rotator(self) -> FVector {
        let forward = self.rotate([1., 0., 0.]);
        if forward[2].abs() > 0.999999 {
            let sign = forward[2].signum();
            let turn = (sign * 2. * self.0[0].atan2(self.0[3]).to_degrees()).rem_euclid(360.);
            return [90. * sign, if turn > 180. { turn - 360. } else { turn }, 0.];
        }
        let right = self.rotate([0., 1., 0.]);
        let up = self.rotate([0., 0., 1.]);
        [
            forward[2].asin().to_degrees(),
            forward[1].atan2(forward[0]).to_degrees(),
            (-right[2]).atan2(up[2]).to_degrees(),
        ]
    }

    /// Recover a unit rotation from the three transformed coordinate axes.
    fn from_axes(axes: [FVector; 3]) -> Self {
        let trace = axes[0][0] + axes[1][1] + axes[2][2];
        let mut q = [0.; 4];
        if trace > 0. {
            q[3] = 0.5 * (1. + trace).sqrt();
            for i in 0..3 {
                let j = (i + 1) % 3;
                let k = (i + 2) % 3;
                q[i] = (axes[j][k] - axes[k][j]) / (4. * q[3]);
            }
        } else {
            let mut i = usize::from(axes[1][1] > axes[0][0]);
            if axes[2][2] > axes[i][i] {
                i = 2
            }
            let j = (i + 1) % 3;
            let k = (i + 2) % 3;
            q[i] = 0.5 * (1. + axes[i][i] - axes[j][j] - axes[k][k]).sqrt();
            let factor = 0.25 / q[i];
            q[j] = (axes[i][j] + axes[j][i]) * factor;
            q[k] = (axes[i][k] + axes[k][i]) * factor;
            q[3] = (axes[j][k] - axes[k][j]) * factor;
        }
        let norm = q.iter().map(|x| x * x).sum::<f64>().sqrt();
        Self(q.map(|x| x / norm))
    }

    /// Extract the component rotation and signed scale from a row-major local instance matrix.
    pub fn instance_transform(matrix: [[f64; 4]; 4]) -> Result<FTransform, String> {
        if !matrix.as_flattened().iter().all(|v| v.is_finite())
            || matrix[3][3] != 1.
            || matrix[..3].iter().any(|axis| axis[3] != 0.)
        {
            return Err("Expected a finite affine instance matrix".into());
        }
        let mut axes: [[f64; 3]; 3] =
            std::array::from_fn(|i| std::array::from_fn(|j| matrix[i][j]));
        let mut scale = axes.map(|axis| axis.iter().map(|v| v * v).sum::<f64>().sqrt());
        let [a, b, c] = axes;
        let det = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
            + a[2] * (b[0] * c[1] - b[1] * c[0]);
        if det < 0. {
            scale[0] = -scale[0];
        }
        let rotation = if scale.iter().any(|s| s.abs() < 1e-8) {
            Self([0., 0., 0., 1.])
        } else {
            for (axis, length) in axes.iter_mut().zip(scale) {
                *axis = axis.map(|v| v / length);
            }
            Self::from_axes(axes)
        };
        if !rotation.0.iter().chain(&scale).all(|v| v.is_finite()) {
            return Err("Invalid instance basis".into());
        }
        Ok(FTransform {
            translation: std::array::from_fn(|i| matrix[3][i]),
            rotation,
            scale,
        })
    }

    /// Reverse a unit quaternion by conjugating its vector part.
    pub fn inverse(self) -> Self {
        let [x, y, z, w] = self.0;
        Self([-x, -y, -z, w])
    }

    /// Rotate a point by the vector and scalar parts of a unit quaternion.
    pub fn rotate(self, v: FVector) -> FVector {
        let [x, y, z, w] = self.0;
        let t = [
            y * v[2] - z * v[1],
            z * v[0] - x * v[2],
            x * v[1] - y * v[0],
        ];
        let u = [
            y * t[2] - z * t[1],
            z * t[0] - x * t[2],
            x * t[1] - y * t[0],
        ];
        array::from_fn(|i| v[i] + 2. * (w * t[i] + u[i]))
    }

    /// Compose a parent rotation with a local rotation.
    pub fn compose(self, local: Self) -> Self {
        let [x, y, z, w] = self.0;
        let [a, b, c, d] = local.0;
        Self([
            w * a + x * d + y * c - z * b,
            w * b + y * d + z * a - x * c,
            w * c + z * d + x * b - y * a,
            w * d - x * a - y * b - z * c,
        ])
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FTransform {
    pub rotation: FQuat,
    pub translation: FVector,
    pub scale: FVector,
}

impl FTransform {
    /// Deserialize a large-world transform in rotation, translation, scale order.
    pub fn read(ar: &mut FArchive<'_>) -> Result<Self, String> {
        Ok(Self {
            rotation: FQuat::read(ar).map_err(|e| format!("Transform quaternion failed: {e}"))?,
            translation: ar
                .doubles()
                .map_err(|e| format!("Transform position failed: {e}"))?,
            scale: ar
                .doubles()
                .map_err(|e| format!("Transform scale failed: {e}"))?,
        })
    }

    /// Scale, rotate and translate a local position.
    pub fn position(self, p: FVector) -> FVector {
        let r = self
            .rotation
            .rotate(array::from_fn(|i| self.scale[i] * p[i]));
        array::from_fn(|i| self.translation[i] + r[i])
    }

    /// Construct the neutral transform used by reflected struct defaults.
    pub fn identity() -> Self {
        Self {
            translation: [0.; 3],
            rotation: FQuat([0., 0., 0., 1.]),
            scale: [1.; 3],
        }
    }

    /// Invert each scale channel while suppressing nearly singular axes.
    pub fn safe_scale_reciprocal(self) -> FVector {
        self.scale
            .map(|v| if v.abs() <= 1.0e-8 { 0. } else { v.recip() })
    }

    /// Undo translation and rotation before reversing nonuniform scale.
    pub fn inverse_position(self, point: FVector) -> FVector {
        let local = self
            .rotation
            .inverse()
            .rotate(array::from_fn(|i| point[i] - self.translation[i]));
        let reciprocal = self.safe_scale_reciprocal();
        array::from_fn(|i| local[i] * reciprocal[i])
    }

    /// Build the inverse in rotation, translation and scale representation.
    pub fn inverse(self) -> Self {
        let rotation = self.rotation.inverse();
        let scale = self.safe_scale_reciprocal();
        let translation = rotation.rotate(array::from_fn(|i| -self.translation[i] * scale[i]));
        Self {
            rotation,
            translation,
            scale,
        }
    }

    /// Transform a direction including scale but excluding translation.
    fn scaled_direction(self, v: FVector) -> FVector {
        self.rotation
            .rotate(array::from_fn(|i| v[i] * self.scale[i]))
    }

    /// Extract the rotational part of a reflected affine product with prescribed scale signs.
    fn reflected_rotation(self, scale: FVector, apply: impl Fn(FVector) -> FVector) -> FQuat {
        let mut axes = [[0.; 3]; 3];
        for (i, axis) in axes.iter_mut().enumerate() {
            let mut basis = [0.; 3];
            basis[i] = self.scale[i];
            let v = apply(self.rotation.rotate(basis));
            let squared = v.iter().map(|x| x * x).sum::<f64>();
            if squared <= 1.0e-8 {
                return FQuat([0., 0., 0., 1.]);
            }
            let factor = scale[i].signum() / squared.sqrt();
            *axis = v.map(|x| x * factor);
        }
        FQuat::from_axes(axes)
    }

    /// Detect reflections requiring the matrix path.
    fn reflected(self, other: Self) -> bool {
        self.scale.iter().chain(&other.scale).any(|x| *x < 0.)
    }

    /// Express world channels in the local space of a parent transform.
    pub fn relative_to(self, parent: Self) -> Self {
        let reciprocal = parent.safe_scale_reciprocal();
        let scale = array::from_fn(|i| self.scale[i] * reciprocal[i]);
        let rotation = if self.reflected(parent) {
            self.reflected_rotation(scale, |v| {
                let unrotated = parent.rotation.inverse().rotate(v);
                array::from_fn(|i| unrotated[i] * reciprocal[i])
            })
        } else {
            parent.rotation.inverse().compose(self.rotation)
        };
        Self {
            translation: parent.inverse_position(self.translation),
            rotation,
            scale,
        }
    }

    /// Compose relative channels while retaining any absolute component channels.
    pub fn child(self, local: Self, absolute: [bool; 3]) -> Self {
        Self {
            translation: if absolute[0] {
                local.translation
            } else {
                self.position(local.translation)
            },
            rotation: if absolute[1] {
                local.rotation
            } else if self.reflected(local) {
                let scale = array::from_fn(|i| self.scale[i] * local.scale[i]);
                local.reflected_rotation(scale, |v| self.scaled_direction(v))
            } else {
                self.rotation.compose(local.rotation)
            },
            scale: if absolute[2] {
                local.scale
            } else {
                array::from_fn(|i| self.scale[i] * local.scale[i])
            },
        }
    }
}

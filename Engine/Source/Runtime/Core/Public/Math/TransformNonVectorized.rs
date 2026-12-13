use super::archive::FArchive;
use std::array;

pub type FVector = [f64; 3];

#[derive(Clone, Copy, Debug)]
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

#[derive(Clone, Copy, Debug)]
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

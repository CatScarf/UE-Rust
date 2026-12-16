use crate::rig_vm_math_library as math_lib;
use ue_core::transform::FTransform;

/// Row-major 4x4 affine matrix matching UE 6 FMatrix layout (row 3 = translation).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMMatrix {
    pub m: [[f64; 4]; 4],
}

impl Default for FRigVMMatrix {
    /// Construct the 4x4 identity matrix.
    fn default() -> Self {
        Self::identity()
    }
}

impl FRigVMMatrix {
    /// Return the 4x4 identity matrix.
    pub fn identity() -> Self {
        Self {
            m: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// Construct a matrix from scaled X/Y/Z basis rows and Origin translation.
    pub fn from_vectors(x: [f64; 3], y: [f64; 3], z: [f64; 3], origin: [f64; 3]) -> Self {
        Self {
            m: [
                [x[0], x[1], x[2], 0.0],
                [y[0], y[1], y[2], 0.0],
                [z[0], z[1], z[2], 0.0],
                [origin[0], origin[1], origin[2], 1.0],
            ],
        }
    }

    /// Convert an FTransform into a 4x4 matrix with scale matching FTransform::ToMatrixWithScale.
    pub fn from_transform(xform: &FTransform) -> Self {
        let q = math_lib::quat_normalize(xform.rotation);
        let (ax, ay, az) = math_lib::quat_axes(q);
        Self::from_vectors(
            math_lib::vec3_scale(ax, xform.scale[0]),
            math_lib::vec3_scale(ay, xform.scale[1]),
            math_lib::vec3_scale(az, xform.scale[2]),
            xform.translation,
        )
    }

    /// Extract scaled basis vectors (X, Y, Z) and Origin from this matrix.
    pub fn to_vectors(&self) -> ([f64; 3], [f64; 3], [f64; 3], [f64; 3]) {
        (
            [self.m[0][0], self.m[0][1], self.m[0][2]],
            [self.m[1][0], self.m[1][1], self.m[1][2]],
            [self.m[2][0], self.m[2][1], self.m[2][2]],
            [self.m[3][0], self.m[3][1], self.m[3][2]],
        )
    }

    /// Decompose this matrix into an FTransform matching FTransform::SetFromMatrix.
    pub fn to_transform(&self) -> FTransform {
        let (x, y, z, origin) = self.to_vectors();
        let sx = math_lib::vec3_len(x);
        let sy = math_lib::vec3_len(y);
        let mut sz = math_lib::vec3_len(z);
        let nx = if sx > 1.0e-8 {
            math_lib::vec3_scale(x, 1.0 / sx)
        } else {
            [1.0, 0.0, 0.0]
        };
        let ny = if sy > 1.0e-8 {
            math_lib::vec3_scale(y, 1.0 / sy)
        } else {
            [0.0, 1.0, 0.0]
        };
        let mut nz = if sz > 1.0e-8 {
            math_lib::vec3_scale(z, 1.0 / sz)
        } else {
            [0.0, 0.0, 1.0]
        };
        if math_lib::vec3_dot(math_lib::vec3_cross(nx, ny), nz) < 0.0 {
            sz = -sz;
            nz = math_lib::vec3_scale(nz, -1.0);
        }
        FTransform {
            translation: origin,
            rotation: math_lib::quat_from_basis(nx, ny, nz),
            scale: [sx, sy, sz],
        }
    }

    /// Multiply two 4x4 matrices (A * B matching UE row-vector convention).
    pub fn mul(&self, other: &Self) -> Self {
        let mut out = [[0.0f64; 4]; 4];
        for (i, out_row) in out.iter_mut().enumerate() {
            for (j, cell) in out_row.iter_mut().enumerate() {
                let mut sum = 0.0;
                for k in 0..4 {
                    sum += self.m[i][k] * other.m[k][j];
                }
                *cell = sum;
            }
        }
        Self { m: out }
    }

    /// Compute the 4x4 matrix inverse via Gauss-Jordan elimination (identity if singular).
    pub fn inverse(&self) -> Self {
        let mut aug = [[0.0f64; 8]; 4];
        for i in 0..4 {
            for j in 0..4 {
                aug[i][j] = self.m[i][j];
                aug[i][j + 4] = if i == j { 1.0 } else { 0.0 };
            }
        }
        for col in 0..4 {
            let mut pivot_row = col;
            let mut max_abs = aug[col][col].abs();
            for (row, rvals) in aug.iter().enumerate().skip(col + 1) {
                let v = rvals[col].abs();
                if v > max_abs {
                    max_abs = v;
                    pivot_row = row;
                }
            }
            if max_abs <= 1.0e-12 {
                return Self::identity();
            }
            aug.swap(col, pivot_row);
            let pivot = aug[col][col];
            for entry in &mut aug[col] {
                *entry /= pivot;
            }
            for row in 0..4 {
                if row == col {
                    continue;
                }
                let factor = aug[row][col];
                if factor != 0.0 {
                    for k in 0..8 {
                        aug[row][k] -= factor * aug[col][k];
                    }
                }
            }
        }
        let mut inv = [[0.0f64; 4]; 4];
        for i in 0..4 {
            inv[i].copy_from_slice(&aug[i][4..8]);
        }
        Self { m: inv }
    }
}

/// Matrix math nodes matching UE 6 RigVMFunction_MathMatrix.
pub struct FRigVMFunctionMathMatrixOps;

impl FRigVMFunctionMathMatrixOps {
    /// Convert FTransform to FRigVMMatrix matching MathMatrixFromTransform / V2.
    pub fn from_transform(xform: &FTransform) -> FRigVMMatrix {
        FRigVMMatrix::from_transform(xform)
    }

    /// Convert FRigVMMatrix to FTransform matching MathMatrixToTransform.
    pub fn to_transform(matrix: &FRigVMMatrix) -> FTransform {
        matrix.to_transform()
    }

    /// Build matrix from basis vectors and origin matching MathMatrixFromVectors.
    pub fn from_vectors(x: [f64; 3], y: [f64; 3], z: [f64; 3], origin: [f64; 3]) -> FRigVMMatrix {
        FRigVMMatrix::from_vectors(x, y, z, origin)
    }

    /// Extract basis vectors and origin matching MathMatrixToVectors.
    pub fn to_vectors(matrix: &FRigVMMatrix) -> ([f64; 3], [f64; 3], [f64; 3], [f64; 3]) {
        matrix.to_vectors()
    }

    /// Multiply two matrices matching MathMatrixMul.
    pub fn mul(a: &FRigVMMatrix, b: &FRigVMMatrix) -> FRigVMMatrix {
        a.mul(b)
    }

    /// Invert a matrix matching MathMatrixInverse.
    pub fn inverse(matrix: &FRigVMMatrix) -> FRigVMMatrix {
        matrix.inverse()
    }
}

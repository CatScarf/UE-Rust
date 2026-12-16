use crate::rig_vm_function_math_quaternion::FRigVMFunctionMathQuaternionOps;
use crate::rig_vm_math_library as math_lib;
use crate::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::{FQuat, FTransform};

/// RBF smoothing kernel selector matching UE 6 ERBFKernelType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigVMRBFKernelType {
    #[default]
    Gaussian,
    Exponential,
    Linear,
    Cubic,
    Quintic,
}

/// Quaternion distance metric matching UE 6 ERBFQuatDistanceType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigVMRBFQuatDistanceType {
    Euclidean,
    #[default]
    ArcLength,
    SwingAngle,
    TwistAngle,
}

/// Vector distance metric matching UE 6 ERBFVectorDistanceType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigVMRBFVectorDistanceType {
    #[default]
    Euclidean,
    Manhattan,
    ArcLength,
}

/// Evaluate an RBF smoothing kernel weight for Distance and Sigma matching UE 6 RBFKernel.
pub fn rbf_kernel_weight(kernel: ERigVMRBFKernelType, distance: f32, sigma: f32) -> f32 {
    let s = sigma.max(1.0e-5);
    let r = (distance / s).abs();
    match kernel {
        ERigVMRBFKernelType::Linear => (1.0 - r).max(0.0),
        ERigVMRBFKernelType::Gaussian => (-r * r).exp(),
        ERigVMRBFKernelType::Exponential => (-r).exp(),
        ERigVMRBFKernelType::Cubic => {
            let t = (1.0 - r).max(0.0);
            t * t * t
        }
        ERigVMRBFKernelType::Quintic => {
            let t = (1.0 - r).max(0.0);
            t * t * t * t * t
        }
    }
}

/// Compute distance between two quaternions under Metric matching UE 6 RBFDistanceMetric.
pub fn rbf_quat_distance(
    a: FQuat,
    b: FQuat,
    metric: ERigVMRBFQuatDistanceType,
    twist_axis: [f64; 3],
) -> f64 {
    let qa = math_lib::quat_normalize(a);
    let qb = math_lib::quat_normalize(b);
    let dot = (qa.0[0] * qb.0[0] + qa.0[1] * qb.0[1] + qa.0[2] * qb.0[2] + qa.0[3] * qb.0[3])
        .abs()
        .clamp(0.0, 1.0);
    match metric {
        ERigVMRBFQuatDistanceType::Euclidean => (2.0 * (1.0 - dot)).max(0.0).sqrt(),
        ERigVMRBFQuatDistanceType::ArcLength => 2.0 * dot.acos(),
        ERigVMRBFQuatDistanceType::SwingAngle => {
            let delta = math_lib::quat_mul(qa, math_lib::quat_inverse(qb));
            let (swing, _) = FRigVMFunctionMathQuaternionOps::swing_twist(delta, twist_axis);
            2.0 * swing.0[3].abs().clamp(0.0, 1.0).acos()
        }
        ERigVMRBFQuatDistanceType::TwistAngle => {
            let delta = math_lib::quat_mul(qa, math_lib::quat_inverse(qb));
            let (_, twist) = FRigVMFunctionMathQuaternionOps::swing_twist(delta, twist_axis);
            2.0 * twist.0[3].abs().clamp(0.0, 1.0).acos()
        }
    }
}

/// Compute distance between two 3D vectors under Metric matching UE 6 RBFDistanceMetric.
pub fn rbf_vector_distance(a: [f64; 3], b: [f64; 3], metric: ERigVMRBFVectorDistanceType) -> f64 {
    let d = math_lib::vec3_sub(a, b);
    match metric {
        ERigVMRBFVectorDistanceType::Euclidean => math_lib::vec3_len(d),
        ERigVMRBFVectorDistanceType::Manhattan => d[0].abs() + d[1].abs() + d[2].abs(),
        ERigVMRBFVectorDistanceType::ArcLength => {
            f64::from(math_lib::FRigVMMathLibrary::angle_between(a, b))
        }
    }
}

/// Solve an N x N symmetric RBF interpolation system and evaluate clipped/normalized weights.
pub fn solve_rbf_weights(
    pair_weights: &[Vec<f64>],
    query_weights: &[f64],
    clip: bool,
    normalize: bool,
) -> Vec<f32> {
    let n = query_weights.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        let mut w = query_weights[0] as f32;
        if clip {
            w = w.clamp(0.0, 1.0);
        }
        if normalize && w > 0.0 {
            w = 1.0;
        }
        return vec![w];
    }
    // Invert regularized Gram matrix A * C = I and compute weights = C * query_weights.
    let mut aug = vec![vec![0.0f64; n + 1]; n];
    for i in 0..n {
        for j in 0..n {
            aug[i][j] = pair_weights[i][j] + if i == j { 1.0e-6 } else { 0.0 };
        }
        aug[i][n] = query_weights[i];
    }
    for col in 0..n {
        let mut pivot = col;
        let mut max_abs = aug[col][col].abs();
        for (row, rvals) in aug.iter().enumerate().skip(col + 1) {
            if rvals[col].abs() > max_abs {
                max_abs = rvals[col].abs();
                pivot = row;
            }
        }
        if max_abs <= 1.0e-12 {
            // Fallback to direct kernel weights if targets are degenerate.
            let mut direct: Vec<f32> = query_weights.iter().map(|&v| v as f32).collect();
            postprocess_weights(&mut direct, clip, normalize);
            return direct;
        }
        aug.swap(col, pivot);
        let diag = aug[col][col];
        for v in &mut aug[col] {
            *v /= diag;
        }
        for row in 0..n {
            if row == col {
                continue;
            }
            let factor = aug[row][col];
            if factor != 0.0 {
                for k in col..=n {
                    aug[row][k] -= factor * aug[col][k];
                }
            }
        }
    }
    let mut weights: Vec<f32> = aug.iter().map(|row| row[n] as f32).collect();
    postprocess_weights(&mut weights, clip, normalize);
    weights
}

/// Apply optional [0, 1] clipping and sum-to-1 normalization to solved RBF weights.
fn postprocess_weights(weights: &mut [f32], clip: bool, normalize: bool) {
    if clip {
        for w in weights.iter_mut() {
            *w = w.clamp(0.0, 1.0);
        }
    }
    if normalize {
        let sum: f32 = weights.iter().copied().sum();
        if sum > 1.0e-6 {
            for w in weights.iter_mut() {
                *w /= sum;
            }
        }
    }
}

/// Additive weighted quaternion blend matching UE 6 AddQuatWithWeight.
pub fn add_quat_with_weight(q: FQuat, v: FQuat, weight: f32) -> FQuat {
    let w = f64::from(weight);
    let b = [v.0[0] * w, v.0[1] * w, v.0[2] * w, v.0[3] * w];
    let dot = q.0[0] * b[0] + q.0[1] * b[1] + q.0[2] * b[2] + q.0[3] * b[3];
    if dot >= 0.0 {
        FQuat([q.0[0] + b[0], q.0[1] + b[1], q.0[2] + b[2], q.0[3] + b[3]])
    } else {
        FQuat([q.0[0] - b[0], q.0[1] - b[1], q.0[2] - b[2], q.0[3] - b[3]])
    }
}

/// Hash a slice of 64-bit values using Murmur64 matching UE 6 RigVMFunction_MathRBFInterpolate.
pub fn hash_rbf_values(values: &[u64], seed: u64) -> u64 {
    const MAGIC: u64 = 0xc6a4_a793_5bd1_e995;
    let mut hash = seed ^ (values.len() as u64).wrapping_mul(MAGIC);
    for &raw in values {
        let mut v = raw.wrapping_mul(MAGIC);
        v ^= v >> 47;
        v = v.wrapping_mul(MAGIC);
        hash ^= v;
        hash = hash.wrapping_mul(MAGIC);
    }
    hash ^= hash >> 47;
    hash = hash.wrapping_mul(MAGIC);
    hash ^= hash >> 47;
    hash
}

/// Hash an f64 normalizing -0.0 and +0.0 to 0 matching UE 6 HashValue(double).
pub fn hash_rbf_f64(v: f64) -> u64 {
    if v == 0.0 { 0 } else { v.to_bits() }
}

/// RBF interpolation functions matching UE 6 RigVMFunction_MathRBFInterpolate*.
pub struct FRigVMFunctionMathRBFInterpolateOps;

impl FRigVMFunctionMathRBFInterpolateOps {
    /// Compute interpolated weights for quaternion targets.
    pub fn quat_weights(
        targets: &[FQuat],
        input: FQuat,
        distance_fn: ERigVMRBFQuatDistanceType,
        kernel: ERigVMRBFKernelType,
        smoothing_angle_deg: f32,
        normalize_output: bool,
        twist_axis: [f64; 3],
    ) -> Vec<f32> {
        let sigma = smoothing_angle_deg.to_radians();
        let n = targets.len();
        let mut gram = vec![vec![0.0f64; n]; n];
        for i in 0..n {
            for j in 0..n {
                let d = rbf_quat_distance(targets[i], targets[j], distance_fn, twist_axis) as f32;
                gram[i][j] = f64::from(rbf_kernel_weight(kernel, d, sigma));
            }
        }
        let query: Vec<f64> = targets
            .iter()
            .map(|&t| {
                let d = rbf_quat_distance(t, input, distance_fn, twist_axis) as f32;
                f64::from(rbf_kernel_weight(kernel, d, sigma))
            })
            .collect();
        solve_rbf_weights(&gram, &query, true, normalize_output)
    }

    /// Compute interpolated weights for 3D vector targets.
    pub fn vector_weights(
        targets: &[[f64; 3]],
        input: [f64; 3],
        distance_fn: ERigVMRBFVectorDistanceType,
        kernel: ERigVMRBFKernelType,
        smoothing_radius: f32,
        normalize_output: bool,
    ) -> Vec<f32> {
        let n = targets.len();
        let mut gram = vec![vec![0.0f64; n]; n];
        for i in 0..n {
            for j in 0..n {
                let d = rbf_vector_distance(targets[i], targets[j], distance_fn) as f32;
                gram[i][j] = f64::from(rbf_kernel_weight(kernel, d, smoothing_radius));
            }
        }
        let query: Vec<f64> = targets
            .iter()
            .map(|&t| {
                let d = rbf_vector_distance(t, input, distance_fn) as f32;
                f64::from(rbf_kernel_weight(kernel, d, smoothing_radius))
            })
            .collect();
        solve_rbf_weights(&gram, &query, true, normalize_output)
    }

    /// Blend scalar float target values using solved RBF weights.
    pub fn blend_floats(values: &[f32], weights: &[f32]) -> f32 {
        values.iter().zip(weights).map(|(&v, &w)| v * w).sum()
    }

    /// Blend 3D vector target values using solved RBF weights.
    pub fn blend_vectors(values: &[[f64; 3]], weights: &[f32]) -> [f64; 3] {
        values.iter().zip(weights).fold([0.0; 3], |acc, (&v, &w)| {
            math_lib::vec3_add(acc, math_lib::vec3_scale(v, f64::from(w)))
        })
    }

    /// Blend linear color target values using solved RBF weights.
    pub fn blend_colors(values: &[FRigVMLinearColor], weights: &[f32]) -> FRigVMLinearColor {
        let mut out = FRigVMLinearColor::new(0.0, 0.0, 0.0, 0.0);
        for (c, &w) in values.iter().zip(weights) {
            out.r += c.r * w;
            out.g += c.g * w;
            out.b += c.b * w;
            out.a += c.a * w;
        }
        out
    }

    /// Blend quaternion target values using UE 6 AddQuatWithWeight + Normalize.
    pub fn blend_quats(values: &[FQuat], weights: &[f32]) -> FQuat {
        let mut out = FQuat([0.0, 0.0, 0.0, 1.0]);
        for (&q, &w) in values.iter().zip(weights) {
            out = add_quat_with_weight(out, q, w);
        }
        math_lib::quat_normalize(out)
    }

    /// Blend transform target values using weighted translation, scale, and AddQuatWithWeight rotation.
    pub fn blend_transforms(values: &[FTransform], weights: &[f32]) -> FTransform {
        let mut translation = [0.0; 3];
        let mut scale = [0.0; 3];
        let mut rotation = FQuat([0.0, 0.0, 0.0, 1.0]);
        for (xf, &w) in values.iter().zip(weights) {
            let wd = f64::from(w);
            translation = math_lib::vec3_add(translation, math_lib::vec3_scale(xf.translation, wd));
            scale = math_lib::vec3_add(scale, math_lib::vec3_scale(xf.scale, wd));
            rotation = add_quat_with_weight(rotation, xf.rotation, w);
        }
        FTransform {
            translation,
            rotation: math_lib::quat_normalize(rotation),
            scale,
        }
    }
}

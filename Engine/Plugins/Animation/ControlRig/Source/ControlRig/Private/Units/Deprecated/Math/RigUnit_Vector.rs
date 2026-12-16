use rig_vm::rig_vm_math_library as math_lib;

/// Legacy 3D vector math rig units matching UE 6 Units/Deprecated/Math/RigUnit_Vector.
pub struct FRigUnitDeprecatedVector;

impl FRigUnitDeprecatedVector {
    /// Component-wise addition `a + b`.
    pub fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        math_lib::vec3_add(a, b)
    }

    /// Component-wise subtraction `a - b`.
    pub fn subtract(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        math_lib::vec3_sub(a, b)
    }

    /// Component-wise multiplication `a * b`.
    pub fn multiply(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
    }

    /// Component-wise division `a / b`, yielding `0.0` on near-zero divisors.
    pub fn divide(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [
            if b[0].abs() <= 1.0e-8 {
                0.0
            } else {
                a[0] / b[0]
            },
            if b[1].abs() <= 1.0e-8 {
                0.0
            } else {
                a[1] / b[1]
            },
            if b[2].abs() <= 1.0e-8 {
                0.0
            } else {
                a[2] / b[2]
            },
        ]
    }

    /// Compute the dot product `a . b`.
    pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
        math_lib::vec3_dot(a, b)
    }

    /// Compute the cross product `a x b`.
    pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        math_lib::vec3_cross(a, b)
    }

    /// Return the normalized vector or `[0, 0, 0]` for near-zero length.
    pub fn unit(v: [f64; 3]) -> [f64; 3] {
        math_lib::vec3_safe_normal(v)
    }

    /// Return Euclidean length of `v`.
    pub fn length(v: [f64; 3]) -> f64 {
        math_lib::vec3_len(v)
    }

    /// Return Euclidean distance between `a` and `b`.
    pub fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
        math_lib::vec3_len(math_lib::vec3_sub(a, b))
    }
}

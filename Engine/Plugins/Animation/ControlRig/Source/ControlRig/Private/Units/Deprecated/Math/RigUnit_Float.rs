/// Legacy float math rig units matching UE 6 Units/Deprecated/Math/RigUnit_Float.
pub struct FRigUnitDeprecatedFloat;

impl FRigUnitDeprecatedFloat {
    /// Multiply two scalar values.
    pub fn multiply(a: f32, b: f32) -> f32 {
        a * b
    }

    /// Add two scalar values.
    pub fn add(a: f32, b: f32) -> f32 {
        a + b
    }

    /// Subtract `b` from `a`.
    pub fn subtract(a: f32, b: f32) -> f32 {
        a - b
    }

    /// Divide `a` by `b`, returning `0.0` when `b` is near zero.
    pub fn divide(a: f32, b: f32) -> f32 {
        if b.abs() <= 1.0e-8 { 0.0 } else { a / b }
    }

    /// Clamp `value` into `[minimum, maximum]`.
    pub fn clamp(value: f32, minimum: f32, maximum: f32) -> f32 {
        value.clamp(minimum.min(maximum), minimum.max(maximum))
    }

    /// Linearly remap `value` from `[source_min, source_max]` to `[target_min, target_max]`.
    pub fn map_range(
        value: f32,
        source_min: f32,
        source_max: f32,
        target_min: f32,
        target_max: f32,
        clamp_result: bool,
    ) -> f32 {
        let span = source_max - source_min;
        let alpha = if span.abs() <= 1.0e-8 {
            0.0
        } else {
            (value - source_min) / span
        };
        let a = if clamp_result {
            alpha.clamp(0.0, 1.0)
        } else {
            alpha
        };
        target_min + (target_max - target_min) * a
    }
}

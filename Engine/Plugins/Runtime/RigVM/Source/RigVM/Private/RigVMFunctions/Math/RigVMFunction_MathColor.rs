use crate::rig_vm_variant::FRigVMLinearColor;

/// Linear color math nodes matching UE 6 RigVMFunction_MathColor.
pub struct FRigVMFunctionMathColorOps;

impl FRigVMFunctionMathColorOps {
    /// Construct a linear color from RGBA components.
    pub fn make(r: f32, g: f32, b: f32, a: f32) -> FRigVMLinearColor {
        FRigVMLinearColor { r, g, b, a }
    }

    /// Construct a grayscale opaque linear color from a float.
    pub fn from_float(value: f32) -> FRigVMLinearColor {
        FRigVMLinearColor {
            r: value,
            g: value,
            b: value,
            a: 1.0,
        }
    }

    /// Construct a grayscale opaque linear color from a double.
    pub fn from_double(value: f64) -> FRigVMLinearColor {
        Self::from_float(value as f32)
    }

    /// Add two linear colors component-wise.
    pub fn add(a: FRigVMLinearColor, b: FRigVMLinearColor) -> FRigVMLinearColor {
        FRigVMLinearColor {
            r: a.r + b.r,
            g: a.g + b.g,
            b: a.b + b.b,
            a: a.a + b.a,
        }
    }

    /// Subtract linear color B from A component-wise.
    pub fn sub(a: FRigVMLinearColor, b: FRigVMLinearColor) -> FRigVMLinearColor {
        FRigVMLinearColor {
            r: a.r - b.r,
            g: a.g - b.g,
            b: a.b - b.b,
            a: a.a - b.a,
        }
    }

    /// Multiply two linear colors component-wise.
    pub fn mul(a: FRigVMLinearColor, b: FRigVMLinearColor) -> FRigVMLinearColor {
        FRigVMLinearColor {
            r: a.r * b.r,
            g: a.g * b.g,
            b: a.b * b.b,
            a: a.a * b.a,
        }
    }

    /// Linearly interpolate between two linear colors in RGBA space.
    pub fn lerp(a: FRigVMLinearColor, b: FRigVMLinearColor, t: f32) -> FRigVMLinearColor {
        FRigVMLinearColor {
            r: a.r + (b.r - a.r) * t,
            g: a.g + (b.g - a.g) * t,
            b: a.b + (b.b - a.b) * t,
            a: a.a + (b.a - a.a) * t,
        }
    }

    /// Interpolate between two linear colors in HSV space matching FLinearColor::LerpUsingHSV.
    pub fn lerp_using_hsv(
        from: FRigVMLinearColor,
        to: FRigVMLinearColor,
        progress: f32,
    ) -> FRigVMLinearColor {
        let hsv_from = rgb_to_hsv(from);
        let hsv_to = rgb_to_hsv(to);
        let mut shortest_dist = hsv_to[0] - hsv_from[0];
        if shortest_dist > 180.0 {
            shortest_dist -= 360.0;
        } else if shortest_dist < -180.0 {
            shortest_dist += 360.0;
        }
        let mut h = (hsv_from[0] + shortest_dist * progress) % 360.0;
        if h < 0.0 {
            h += 360.0;
        }
        let s = hsv_from[1] + (hsv_to[1] - hsv_from[1]) * progress;
        let v = hsv_from[2] + (hsv_to[2] - hsv_from[2]) * progress;
        let a = from.a + (to.a - from.a) * progress;
        hsv_to_rgb(h, s, v, a)
    }
}

/// Convert linear RGB to HSV (H in [0, 360), S, V in [0, 1]).
fn rgb_to_hsv(c: FRigVMLinearColor) -> [f32; 3] {
    let max_c = c.r.max(c.g).max(c.b);
    let min_c = c.r.min(c.g).min(c.b);
    let delta = max_c - min_c;
    let h = if delta <= 1.0e-8 {
        0.0
    } else if max_c == c.r {
        60.0 * (((c.g - c.b) / delta) % 6.0)
    } else if max_c == c.g {
        60.0 * (((c.b - c.r) / delta) + 2.0)
    } else {
        60.0 * (((c.r - c.g) / delta) + 4.0)
    };
    let h_norm = if h < 0.0 { h + 360.0 } else { h };
    let s = if max_c <= 1.0e-8 { 0.0 } else { delta / max_c };
    [h_norm, s, max_c]
}

/// Convert HSV (H in [0, 360)) back to linear RGBA.
fn hsv_to_rgb(h: f32, s: f32, v: f32, a: f32) -> FRigVMLinearColor {
    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    FRigVMLinearColor {
        r: r1 + m,
        g: g1 + m,
        b: b1 + m,
        a,
    }
}

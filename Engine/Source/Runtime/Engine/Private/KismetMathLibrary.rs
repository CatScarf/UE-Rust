use core_uobject::frame::Value;
use ue_core::transform::{FQuat, FTransform};

pub struct UKismetMathLibrary;

impl UKismetMathLibrary {
    /// Describe writable vector arguments for both native and input-adapted calls.
    pub(crate) fn references(name: &str) -> &'static [usize] {
        match name {
            "RandomFloatFromStream" | "Vector_Normalize" | "Vector_Set" | "Vector_Assign" => &[0],
            _ => crate::kismet_array::UKismetArrayLibrary::references(name),
        }
    }

    /// Expose the output pins shared by all Blueprint receivers.
    pub(crate) const OUTPUTS: &'static [(&'static str, &'static [usize])] = &[
        ("BreakVector2D", &[1, 2]),
        ("BreakVector", &[1, 2, 3]),
        ("BreakRotator", &[1, 2, 3]),
        ("BreakTransform", &[1, 2, 3]),
        ("Array_Get", &[2]),
    ];

    /// Interpolate through the shortest wrapped angle on each rotator axis.
    fn r_interp_to(current: [f64; 3], target: [f64; 3], dt: f32, rate: f32) -> [f64; 3] {
        if dt == 0. || current == target {
            return current;
        }
        if rate <= 0. {
            return target;
        }
        let normalize = |angle: f64| {
            let v = angle.rem_euclid(360.);
            if v > 180. { v - 360. } else { v }
        };
        let delta: [f64; 3] = std::array::from_fn(|i| normalize(target[i] - current[i]));
        if delta.iter().all(|d| d.abs() <= 1e-4) {
            return target;
        }
        let alpha = f64::from((dt * rate).clamp(0., 1.));
        std::array::from_fn(|i| normalize(current[i] + delta[i] * alpha))
    }

    /// Handle arithmetic, split pins and spatial helpers before object-specific functions.
    pub fn invoke(name: &str, args: &mut [Value]) -> Option<Value> {
        match (name, &mut *args) {
            ("MakeRandomStream", [Value::Int(seed)]) => {
                return Some(Value::Struct(
                    "RandomStream".into(),
                    vec![Value::Int(*seed), Value::Int(*seed)],
                ));
            }
            ("RandomFloatFromStream", [Value::Struct(kind, fields)]) if kind == "RandomStream" => {
                let [_, Value::Int(seed)] = fields.as_mut_slice() else {
                    return None;
                };
                *seed = seed.wrapping_mul(196_314_165).wrapping_add(907_633_515);
                return Some(Value::Float(
                    f32::from_bits(0x3f80_0000 | ((*seed as u32) >> 9)) - 1.,
                ));
            }
            ("Now", []) => {
                let time = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()?;
                let ticks = i64::try_from(time.as_nanos() / 100)
                    .ok()?
                    .checked_add(621_355_968_000_000_000)?;
                return Some(Value::Struct(
                    "DateTime".into(),
                    vec![Value::Int(ticks as i32), Value::Int((ticks >> 32) as i32)],
                ));
            }
            ("GetSecond", [Value::Struct(kind, fields)]) if kind == "DateTime" => {
                let [Value::Int(low), Value::Int(high)] = fields.as_slice() else {
                    return None;
                };
                let ticks = (i64::from(*high) << 32) | i64::from(*low as u32);
                return Some(Value::Int(((ticks / 10_000_000) % 60) as i32));
            }
            _ => {}
        }
        match (name, &*args) {
            (
                "FInterpTo",
                [
                    Value::Float(a),
                    Value::Float(b),
                    Value::Float(dt),
                    Value::Float(rate),
                ],
            ) => {
                let delta = b - a;
                return Some(Value::Float(if *rate <= 0. || delta * delta < 1e-8 {
                    *b
                } else {
                    a + delta * (dt * rate).clamp(0., 1.)
                }));
            }
            ("FClamp", [Value::Float(v), Value::Float(low), Value::Float(high)]) => {
                return Some(Value::Float(if v < low {
                    *low
                } else if v > high {
                    *high
                } else {
                    *v
                }));
            }
            ("LessEqual_FloatFloat", [Value::Float(a), Value::Float(b)]) => {
                return Some(Value::Bool(a <= b));
            }
            (
                "SelectColor",
                [
                    a @ Value::Struct(left, _),
                    b @ Value::Struct(right, _),
                    Value::Bool(pick),
                ],
            ) if left == "LinearColor" && left == right => {
                return Some(if *pick { a.clone() } else { b.clone() });
            }
            ("SelectFloat", [Value::Float(a), Value::Float(b), Value::Bool(pick)]) => {
                return Some(Value::Float(if *pick { *a } else { *b }));
            }
            ("FMin", [Value::Float(a), Value::Float(b)]) => return Some(Value::Float(a.min(*b))),
            ("FMin", [Value::Double(a), Value::Double(b)]) => {
                return Some(Value::Double(a.min(*b)));
            }
            ("FMax", [Value::Float(a), Value::Float(b)]) => return Some(Value::Float(a.max(*b))),
            ("FMax", [Value::Double(a), Value::Double(b)]) => {
                return Some(Value::Double(a.max(*b)));
            }
            ("Conv_VectorToLinearColor", [Value::Vector([x, y, z])]) => {
                return Some(Value::Struct(
                    "LinearColor".into(),
                    vec![
                        Value::Float(*x as f32),
                        Value::Float(*y as f32),
                        Value::Float(*z as f32),
                        Value::Float(1.),
                    ],
                ));
            }
            ("ClampAngle", [Value::Float(angle), Value::Float(min), Value::Float(max)]) => {
                let wrap = |x: f32| {
                    let v = x.rem_euclid(360.);
                    if v > 180. { v - 360. } else { v }
                };
                let range = (*max - *min).rem_euclid(360.) * 0.5;
                let middle = min + range;
                let delta = wrap(angle - middle);
                return Some(Value::Float(wrap(middle + delta.clamp(-range, range))));
            }
            ("Greater_FloatFloat", [Value::Float(a), Value::Float(b)]) => {
                return Some(Value::Bool(a > b));
            }
            ("GreaterEqual_DoubleDouble", [Value::Double(a), Value::Double(b)]) => {
                return Some(Value::Bool(a >= b));
            }
            ("Add_FloatFloat", [Value::Float(a), Value::Float(b)]) => {
                return Some(Value::Float(a + b));
            }
            ("Subtract_FloatFloat", [Value::Float(a), Value::Float(b)]) => {
                return Some(Value::Float(a - b));
            }
            ("GreaterEqual_FloatFloat", [Value::Float(a), Value::Float(b)]) => {
                return Some(Value::Bool(a >= b));
            }
            ("Divide_FloatFloat", [Value::Float(a), Value::Float(b)]) => {
                if *b == 0. {
                    tracing::warn!("Divide_FloatFloat by zero");
                    return Some(Value::Float(0.));
                }
                return Some(Value::Float(a / b));
            }
            ("Multiply_IntFloat", [Value::Int(i), Value::Float(x)]) => {
                return Some(Value::Float(*i as f32 * x));
            }
            (
                "RInterpTo",
                [
                    Value::Rotator(current),
                    Value::Rotator(target),
                    Value::Float(dt),
                    Value::Float(rate),
                ],
            ) => {
                return Some(Value::Rotator(Self::r_interp_to(
                    *current, *target, *dt, *rate,
                )));
            }
            (
                "MapRangeUnclamped" | "MapRangeClamped",
                [
                    Value::Double(x),
                    Value::Double(a),
                    Value::Double(b),
                    Value::Double(c),
                    Value::Double(d),
                ],
            ) => {
                let mut alpha = if (b - a).abs() < 1e-8 {
                    if x >= b { 1. } else { 0. }
                } else {
                    (x - a) / (b - a)
                };
                if name == "MapRangeClamped" {
                    alpha = alpha.clamp(0., 1.)
                }
                return Some(Value::Double(c + (d - c) * alpha));
            }
            (
                "FInterpTo",
                [
                    Value::Double(a),
                    Value::Double(b),
                    Value::Double(dt),
                    Value::Double(rate),
                ],
            ) => {
                let delta = b - a;
                return Some(Value::Double(if *rate <= 0. || delta * delta < 1e-8 {
                    *b
                } else {
                    a + delta * (dt * rate).clamp(0., 1.)
                }));
            }
            ("BooleanAND", [Value::Bool(a), Value::Bool(b)]) => return Some(Value::Bool(*a && *b)),
            ("BooleanOR", [Value::Bool(a), Value::Bool(b)]) => return Some(Value::Bool(*a || *b)),
            ("Subtract_DoubleDouble", [Value::Double(a), Value::Double(b)]) => {
                return Some(Value::Double(a - b));
            }
            ("NormalizeToRange", [Value::Double(x), Value::Double(low), Value::Double(high)]) => {
                let v = if low == high {
                    if x < low { 0. } else { 1. }
                } else {
                    (x - low.min(*high)) / (high - low).abs()
                };
                return Some(Value::Double(v));
            }
            ("Add_DoubleDouble", [Value::Double(a), Value::Double(b)]) => {
                return Some(Value::Double(a + b));
            }
            ("Sin", [Value::Double(x)]) => return Some(Value::Double(x.sin())),
            ("NotEqual_ByteByte", [Value::Int(a), Value::Int(b)]) => {
                return Some(Value::Bool(a != b));
            }
            ("Abs", [Value::Double(x)]) => return Some(Value::Double(x.abs())),
            ("EqualEqual_DoubleDouble", [Value::Double(x), Value::Double(y)]) => {
                return Some(Value::Bool(x == y));
            }
            (
                "SelectColor",
                [
                    a @ Value::Struct(left, _),
                    b @ Value::Struct(right, _),
                    Value::Bool(pick),
                ],
            ) if left == "LinearColor" && left == right => {
                return Some(if *pick { a.clone() } else { b.clone() });
            }
            ("SelectFloat", [Value::Double(a), Value::Double(b), Value::Bool(pick)]) => {
                return Some(Value::Double(if *pick { *a } else { *b }));
            }
            ("Multiply_DoubleDouble", [Value::Double(a), Value::Double(b)]) => {
                return Some(Value::Double(a * b));
            }
            ("Divide_DoubleDouble", [Value::Double(a), Value::Double(b)]) => {
                return Some(Value::Double(if *b == 0. {
                    tracing::warn!("Blueprint double division by zero");
                    0.
                } else {
                    a / b
                }));
            }
            ("Multiply_VectorFloat", [Value::Vector(v), Value::Float(s)]) => {
                return Some(Value::Vector(v.map(|x| x * f64::from(*s))));
            }
            ("Divide_VectorFloat", [Value::Vector(v), Value::Float(s)]) => {
                let d = f64::from(*s);
                return Some(Value::Vector(if d == 0. {
                    [0.; 3]
                } else {
                    v.map(|x| x / d)
                }));
            }
            ("Divide_VectorFloat", [Value::Vector(v), Value::Double(d)]) => {
                return Some(Value::Vector(if *d == 0. {
                    [0.; 3]
                } else {
                    v.map(|x| x / *d)
                }));
            }
            ("Multiply_Vector2DFloat", [Value::Vector2(v), Value::Float(s)]) => {
                return Some(Value::Vector2(v.map(|x| x * f64::from(*s))));
            }
            ("Lerp", [Value::Float(a), Value::Float(b), Value::Float(t)]) => {
                return Some(Value::Float(a + (b - a) * t));
            }
            ("Lerp", [Value::Double(a), Value::Double(b), Value::Double(t)]) => {
                return Some(Value::Double(a + (b - a) * t));
            }
            ("Less_DoubleDouble", [Value::Double(a), Value::Double(b)]) => {
                return Some(Value::Bool(a < b));
            }
            ("Greater_DoubleDouble", [Value::Double(a), Value::Double(b)]) => {
                return Some(Value::Bool(a > b));
            }
            ("FClamp", [Value::Double(value), Value::Double(lo), Value::Double(hi)]) => {
                return Some(Value::Double(if value < lo {
                    *lo
                } else if value < hi {
                    *value
                } else {
                    *hi
                }));
            }
            _ => {}
        }
        if let Some(value) = Self::integer(name, args) {
            return Some(value);
        }
        match (name, &mut *args) {
            ("BreakVector", [Value::Vector(v), x, y, z]) => {
                *x = Value::Double(v[0]);
                *y = Value::Double(v[1]);
                *z = Value::Double(v[2]);
            }
            ("BreakVector2D", [Value::Vector2(v), x, y]) => {
                *x = Value::Double(v[0]);
                *y = Value::Double(v[1]);
            }
            ("BreakRot", [Value::Rotator(v), pitch, yaw, roll]) => {
                *pitch = Value::Float(v[0] as f32);
                *yaw = Value::Float(v[1] as f32);
                *roll = Value::Float(v[2] as f32);
            }
            ("BreakRotator", [Value::Rotator(v), roll, pitch, yaw]) => {
                *roll = Value::Float(v[2] as f32);
                *pitch = Value::Float(v[0] as f32);
                *yaw = Value::Float(v[1] as f32);
            }
            ("BreakTransform", [Value::Transform(t), p, r, s]) => {
                *p = Value::Vector(t.translation);
                *r = Value::Rotator(t.rotation.rotator());
                *s = Value::Vector(t.scale);
            }
            ("Vector_Assign", [Value::Vector(v), Value::Vector(source)]) => *v = *source,
            (
                "Vector_Set",
                [
                    Value::Vector(v),
                    Value::Double(x),
                    Value::Double(y),
                    Value::Double(z),
                ],
            ) => *v = [*x, *y, *z],
            ("Vector_Normalize", [Value::Vector(v), Value::Float(tolerance)]) => {
                let squared = Self::length_squared(*v);
                if squared > f64::from(*tolerance) {
                    let factor = squared.sqrt().recip();
                    *v = v.map(|n| n * factor);
                }
            }
            _ => return Self::spatial(name, args).or_else(|| Self::vector(name, args)),
        }
        Some(Value::Void)
    }

    /// Evaluate large-world rotations and transformations with the native axis conventions.
    fn spatial(name: &str, args: &[Value]) -> Option<Value> {
        use Value::{Float, Rotator, Transform, Vector};
        Some(match (name, args) {
            ("RLerp", [Rotator(a), Rotator(b), Float(t), Value::Bool(short)]) => {
                let alpha = f64::from(*t);
                Rotator(if *short {
                    FQuat::from_rotator(*a)
                        .slerp(FQuat::from_rotator(*b), alpha)
                        .rotator()
                } else {
                    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * alpha)
                })
            }
            ("MakeRotator", [Float(roll), Float(pitch), Float(yaw)]) => {
                Rotator([*pitch, *yaw, *roll].map(f64::from))
            }
            ("FindLookAtRotation", [Vector(a), Vector(b)]) => {
                let direction = std::array::from_fn(|i| b[i] - a[i]);
                return Self::spatial("Conv_VectorToRotator", &[Vector(direction)]);
            }
            ("Conv_VectorToRotator", [Vector([x, y, z])]) => Rotator([
                z.atan2(x.hypot(*y)).to_degrees(),
                y.atan2(*x).to_degrees(),
                0.,
            ]),
            ("Conv_RotatorToVector" | "GetForwardVector", [Rotator(r)]) => {
                Vector(FQuat::from_rotator(*r).rotate([1., 0., 0.]))
            }
            ("GetRightVector", [Rotator(r)]) => {
                Vector(FQuat::from_rotator(*r).rotate([0., 1., 0.]))
            }
            ("GetUpVector", [Rotator(r)]) => Vector(FQuat::from_rotator(*r).rotate([0., 0., 1.])),
            ("GreaterGreater_VectorRotator", [Vector(v), Rotator(r)]) => {
                Vector(FQuat::from_rotator(*r).rotate(*v))
            }
            ("LessLess_VectorRotator", [Vector(v), Rotator(r)]) => {
                Vector(FQuat::from_rotator(*r).inverse().rotate(*v))
            }
            ("MakeTransform", [Vector(p), Rotator(r), Vector(s)]) => {
                Transform(Box::new(FTransform {
                    rotation: FQuat::from_rotator(*r),
                    translation: *p,
                    scale: *s,
                }))
            }
            ("Conv_VectorToTransform", [Vector(p)]) => Transform(Box::new(FTransform {
                translation: *p,
                ..FTransform::identity()
            })),
            ("Conv_RotatorToTransform", [Rotator(r)]) => Transform(Box::new(FTransform {
                rotation: FQuat::from_rotator(*r),
                ..FTransform::identity()
            })),
            ("TransformLocation", [Transform(t), Vector(p)]) => Vector(t.position(*p)),
            ("TransformDirection", [Transform(t), Vector(p)]) => Vector(t.rotation.rotate(*p)),
            ("InverseTransformLocation", [Transform(t), Vector(p)]) => {
                Vector(t.inverse_position(*p))
            }
            ("InverseTransformDirection", [Transform(t), Vector(p)]) => {
                Vector(t.rotation.inverse().rotate(*p))
            }
            ("InvertTransform", [Transform(t)]) => Transform(Box::new(t.inverse())),
            ("ComposeTransforms", [Transform(a), Transform(b)]) => {
                Transform(Box::new(b.child(**a, [false; 3])))
            }
            ("MakeRelativeTransform", [Transform(a), Transform(b)]) => {
                Transform(Box::new(a.relative_to(**b)))
            }
            _ => return None,
        })
    }

    /// Compute the squared magnitude without a square root.
    fn length_squared(v: [f64; 3]) -> f64 {
        v.iter().map(|n| n * n).sum()
    }

    /// Normalize above the squared tolerance while preserving zero directions.
    fn normal(v: [f64; 3], tolerance: f64) -> [f64; 3] {
        let squared = Self::length_squared(v);
        if squared == 1. {
            v
        } else if squared < tolerance || squared == 0. {
            [0.; 3]
        } else {
            let scale = squared.sqrt().recip();
            v.map(|n| n * scale)
        }
    }

    /// Evaluate vector constructors, length, comparison and direction nodes.
    fn vector(name: &str, args: &[Value]) -> Option<Value> {
        use Value::{Bool, Double, Float, Vector, Vector2};
        Some(match (name, args) {
            ("VInterpTo", [Vector(a), Vector(b), Float(dt), Float(rate)]) => {
                let delta = std::array::from_fn(|i| b[i] - a[i]);
                if *rate <= 0. || Self::length_squared(delta) < 1e-4 {
                    Vector(*b)
                } else {
                    let t = f64::from((dt * rate).clamp(0., 1.));
                    Vector(std::array::from_fn(|i| a[i] + delta[i] * t))
                }
            }
            ("VLerp", [Vector(a), Vector(b), Float(alpha)]) => Vector(std::array::from_fn(|i| {
                a[i] + (b[i] - a[i]) * f64::from(*alpha)
            })),
            ("VLerp", [Vector(a), Vector(b), Double(alpha)]) => {
                Vector(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * alpha))
            }
            ("MakeVector", [Float(x), Float(y), Float(z)]) => Vector([*x, *y, *z].map(f64::from)),
            ("MakeVector", [Double(x), Double(y), Double(z)]) => Vector([*x, *y, *z]),
            ("MakeVector2D", [Double(x), Double(y)]) => Vector2([*x, *y]),
            ("Conv_VectorToVector2D", [Vector([x, y, _])]) => Vector2([*x, *y]),
            ("Conv_Vector2DToVector", [Vector2([x, y]), Double(z)]) => Vector([*x, *y, *z]),
            ("Conv_DoubleToVector", [Double(x)]) => Vector([*x; 3]),
            ("Conv_IntToVector", [Value::Int(x)]) => Vector([f64::from(*x); 3]),
            ("Vector_Zero", []) => Vector([0.; 3]),
            ("Vector_One", []) => Vector([1.; 3]),
            ("Vector_Forward", []) => Vector([1., 0., 0.]),
            ("Vector_Backward", []) => Vector([-1., 0., 0.]),
            ("Vector_Up", []) => Vector([0., 0., 1.]),
            ("Vector_Down", []) => Vector([0., 0., -1.]),
            ("Vector_Left", []) => Vector([0., -1., 0.]),
            ("Vector_Right", []) => Vector([0., 1., 0.]),
            ("Vector_IsZero", [Vector(a)]) => Bool(*a == [0.; 3]),
            ("Vector_IsNAN", [Vector(a)]) => Bool(a.iter().any(|v| !v.is_finite())),
            ("Vector_IsNearlyZero", [Vector(a), Float(t)]) => {
                Bool(a.iter().all(|n| n.abs() <= f64::from(*t)))
            }
            ("Vector_IsUnit", [Vector(a), Float(t)]) => {
                Bool((Self::length_squared(*a) - 1.).abs() < f64::from(*t))
            }
            ("Normal", [Vector(a), Float(t)]) => Vector(Self::normal(*a, f64::from(*t))),
            ("Vector_Normal2D", [Vector([x, y, _]), Float(t)]) => {
                Vector(Self::normal([*x, *y, 0.], f64::from(*t)))
            }
            ("VSize" | "VSizeSquared" | "VSizeXY" | "VSizeXYSquared", [Vector(a)]) => {
                let mut v = *a;
                if name.contains("XY") {
                    v[2] = 0.
                }
                let n = Self::length_squared(v);
                Double(if name.ends_with("Squared") {
                    n
                } else {
                    n.sqrt()
                })
            }
            ("Dot_VectorVector", [Vector(a), Vector(b)]) => {
                Double(a.iter().zip(b).map(|(x, y)| x * y).sum())
            }
            ("Cross_VectorVector", [Vector(a), Vector(b)]) => Vector(std::array::from_fn(|i| {
                let j = (i + 1) % 3;
                let k = (i + 2) % 3;
                a[j] * b[k] - a[k] * b[j]
            })),
            (
                "EqualExactly_VectorVector" | "NotEqualExactly_VectorVector",
                [Vector(a), Vector(b)],
            ) => Bool((a == b) ^ name.starts_with("Not")),
            (
                "EqualEqual_VectorVector" | "NotEqual_VectorVector",
                [Vector(a), Vector(b), Float(t)],
            ) => {
                let equal = a.iter().zip(b).all(|(x, y)| (x - y).abs() <= f64::from(*t));
                Bool(equal ^ name.starts_with("Not"))
            }
            (
                "Vector_Distance"
                | "Vector_DistanceSquared"
                | "Vector_Distance2D"
                | "Vector_Distance2DSquared",
                [Vector(a), Vector(b)],
            ) => {
                let mut d = std::array::from_fn(|i| a[i] - b[i]);
                if name.contains("2D") {
                    d[2] = 0.
                }
                let n = Self::length_squared(d);
                Double(if name.ends_with("Squared") {
                    n
                } else {
                    n.sqrt()
                })
            }
            ("GetDirectionUnitVector", [Vector(a), Vector(b)]) => {
                Vector(Self::normal(std::array::from_fn(|i| b[i] - a[i]), 1.0e-8))
            }
            (_, [Vector(a), rhs]) => Self::arithmetic(name, *a, rhs)?,
            _ => return None,
        })
    }

    /// Apply the vector overload selected by the compiler and reject mismatched pins.
    fn arithmetic(name: &str, a: [f64; 3], rhs: &Value) -> Option<Value> {
        let (operation, suffix) = name.split_once("_Vector")?;
        let b = match (suffix, rhs) {
            ("Int", Value::Int(i)) => [f64::from(*i as f32); 3],
            ("Float", Value::Double(d)) => [*d; 3],
            ("Float", Value::Float(f)) => [f64::from(*f); 3],
            ("Vector", Value::Vector(v)) => *v,
            _ => return None,
        };
        let result = match operation {
            "Add" => std::array::from_fn(|i| a[i] + b[i]),
            "Subtract" => std::array::from_fn(|i| a[i] - b[i]),
            "Multiply" => std::array::from_fn(|i| a[i] * b[i]),
            "Divide" if b.contains(&0.) => {
                tracing::warn!(
                    operation = name,
                    "Zero divisor in Blueprint vector division"
                );
                [0.; 3]
            }
            "Divide" => std::array::from_fn(|i| a[i] / b[i]),
            _ => return None,
        };
        Some(Value::Vector(result))
    }

    /// Evaluate integer loop control and arithmetic with fixed-width VM values.
    pub(crate) fn integer(name: &str, args: &[Value]) -> Option<Value> {
        use Value::{Bool, Int};
        Some(match (name, args) {
            ("Not_Int", [Int(n)]) => Int(!n),
            ("Abs_Int", [Int(n)]) => Int(n.wrapping_abs()),
            ("Min", [Int(a), Int(b)]) => Int(*a.min(b)),
            ("Max", [Int(a), Int(b)]) => Int(*a.max(b)),
            ("Clamp", [Int(n), Int(lo), Int(hi)]) => Int(if n < lo { *lo } else { *n.min(hi) }),
            (op, [Int(a), Int(b)]) => match op {
                "Add_IntInt" => Int(a.wrapping_add(*b)),
                "Subtract_IntInt" => Int(a.wrapping_sub(*b)),
                "Multiply_IntInt" => Int(a.wrapping_mul(*b)),
                "Divide_IntInt" | "Percent_IntInt" if *b == 0 => {
                    tracing::warn!(
                        operation = op,
                        numerator = *a,
                        "Zero divisor in Blueprint integer operation"
                    );
                    Int(0)
                }
                "Divide_IntInt" => Int(a.wrapping_div(*b)),
                "Percent_IntInt" => Int(a.wrapping_rem(*b)),
                "Less_IntInt" => Bool(a < b),
                "LessEqual_IntInt" => Bool(a <= b),
                "Greater_IntInt" => Bool(a > b),
                "GreaterEqual_IntInt" => Bool(a >= b),
                "EqualEqual_IntInt" => Bool(a == b),
                "NotEqual_IntInt" => Bool(a != b),
                "And_IntInt" => Int(a & b),
                "Or_IntInt" => Int(a | b),
                "Xor_IntInt" => Int(a ^ b),
                _ => return None,
            },
            _ => return None,
        })
    }
}

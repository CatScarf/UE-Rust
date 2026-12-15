use crate::rich_curve::FRichCurveKey;

const SMALL_NUMBER: f64 = 1e-8;
const THIRD: f32 = 1. / 3.;

/// Preserve the sign of a real cubic root on negative inputs.
fn signed_root(x: f64) -> f64 {
    if x > 0. {
        x.powf(1. / 3.)
    } else if x < 0. {
        -(-x).powf(1. / 3.)
    } else {
        0.
    }
}

/// Solve the normalized cubic and undo the translation on each real solution.
pub fn solve_cubic([d, c, b, a]: [f64; 4], roots: &mut [f64; 3]) -> usize {
    let divisor = if a == 0. {
        SMALL_NUMBER * SMALL_NUMBER
    } else {
        a
    };
    let quadratic = b / divisor;
    let linear = c / divisor;
    let constant = d / divisor;
    let square = quadratic * quadratic;
    let p = (1. / 3.) * (-(1. / 3.) * square + linear);
    let q = 0.5 * ((2. / 27.) * quadratic * square - (1. / 3.) * quadratic * linear + constant);
    let cube = p * p * p;
    let discriminant = q * q + cube;
    let count = if discriminant.abs() <= SMALL_NUMBER {
        if q.abs() <= SMALL_NUMBER {
            roots[0] = 0.;
            1
        } else {
            let root = signed_root(-q);
            roots[0] = 2. * root;
            roots[1] = -root;
            2
        }
    } else if discriminant < 0. {
        let angle = (1. / 3.) * (-q / (-cube).sqrt()).acos();
        let radius = 2. * (-p).sqrt();
        roots[0] = radius * angle.cos();
        roots[1] = -radius * (angle + std::f64::consts::FRAC_PI_3).cos();
        roots[2] = -radius * (angle - std::f64::consts::FRAC_PI_3).cos();
        3
    } else {
        let radical = discriminant.sqrt();
        roots[0] = signed_root(radical - q) - signed_root(radical + q);
        1
    };
    for root in &mut roots[..count] {
        *root -= (1. / 3.) * quadratic;
    }
    count
}

/// Change from cubic control coordinates to ascending polynomial coefficients.
pub fn bezier_to_power([p0, p1, p2, p3]: [f64; 4]) -> [f64; 4] {
    let a = p1 - p0;
    let b = p2 - p1;
    let c = p3 - p2;
    let delta = b - a;
    [p0, 3. * a, 3. * delta, c - b - delta]
}

/// Evaluate the control polygon through three successive interpolation levels.
pub fn bezier_interp([a, b, c, d]: [f32; 4], t: f32) -> f32 {
    let mix = |x: f32, y: f32| x + (y - x) * t;
    let left = mix(a, b);
    let mid = mix(b, c);
    let right = mix(c, d);
    mix(mix(left, mid), mix(mid, right))
}

/// Resolve the last in-range crossing when weighted handles fold the time axis.
fn time_fraction(handles: [f32; 2], target: f32) -> f32 {
    let mut polynomial = bezier_to_power([0., handles[0].into(), handles[1].into(), 1.]);
    polynomial[0] -= f64::from(target);
    let mut roots = [0.; 3];
    let count = solve_cubic(polynomial, &mut roots);
    if count == 1 {
        return roots[0] as f32;
    }
    let mut best = None;
    for &sample in &roots[..count] {
        if (-SMALL_NUMBER..=1. + SMALL_NUMBER).contains(&sample) && best.is_none_or(|v| sample > v)
        {
            best = Some(sample);
        }
    }
    best.unwrap_or(0.) as f32
}

/// Convert a tangent to a 2D handle, deriving its chord length for unweighted endpoints.
fn handle(slope: f32, weight: Option<f32>, span: f32) -> [f32; 2] {
    let (sin, cos) = slope.atan().sin_cos();
    let length = weight.unwrap_or_else(|| {
        let rise = span * slope;
        (span * span + rise * rise).sqrt() * THIRD
    });
    [cos * length, sin * length]
}

/// Invert the Bezier time component before evaluating the weighted ordinate.
fn weighted_eval_for_two_keys(left: &FRichCurveKey, right: &FRichCurveKey, alpha: f32) -> f32 {
    let start = f64::from(left.time);
    let end = f64::from(right.time);
    let span = (end - start) as f32;
    let a = handle(left.leave, left.leave_weight, span);
    let b = handle(right.arrive, right.arrive_weight, span);
    let x1 = (start + f64::from(a[0])) as f32;
    let x2 = (end - f64::from(b[0])) as f32;
    let times = [x1, x2].map(|x| (f64::from(x) - start) as f32 / span);
    let t = time_fraction(times, alpha);
    bezier_interp(
        [
            left.value,
            left.value + a[1],
            right.value - b[1],
            right.value,
        ],
        t,
    )
}

/// Interpolate a key segment according to the outgoing key's interpolation mode.
pub fn eval_for_two_keys(left: &FRichCurveKey, right: &FRichCurveKey, time: f32) -> f32 {
    let span = right.time - left.time;
    if span <= 0. {
        return left.value;
    }
    let t = (time - left.time) / span;
    match left.interpolation {
        0 => left.value + (right.value - left.value) * t,
        1 => {
            if time < right.time {
                left.value
            } else {
                right.value
            }
        }
        _ if left.leave_weight.is_none() && right.arrive_weight.is_none() => {
            let first = left.value + left.leave * span * THIRD;
            let second = right.value - right.arrive * span * THIRD;
            bezier_interp([left.value, first, second, right.value], t)
        }
        _ => weighted_eval_for_two_keys(left, right, t),
    }
}

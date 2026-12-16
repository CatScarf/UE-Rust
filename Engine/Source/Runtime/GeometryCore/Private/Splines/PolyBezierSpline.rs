use crate::math_util::FMathd;
use crate::spline_type_id::FSplineTypeId;

/// Cubic poly-Bezier anchor with incoming/outgoing tangent handles matching UE 6 TPolyBezierSpline::FAnchor.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FPolyBezierAnchor3d {
    pub in_handle: [f64; 3],
    pub anchor: [f64; 3],
    pub out_handle: [f64; 3],
}

/// Multi-segment cubic Bezier spline in 3D matching UE 6 TPolyBezierSpline<FVector3d>.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FPolyBezierSpline3d {
    pub anchors: Vec<FPolyBezierAnchor3d>,
    pub closed: bool,
}

impl FPolyBezierSpline3d {
    /// Return the static spline type identifier for 3D PolyBezier splines.
    pub fn type_id() -> FSplineTypeId {
        FSplineTypeId::from_names("PolyBezier", "FVector3d")
    }

    /// Construct a straight line cubic Bezier spline from `start` to `end` matching CreateLine.
    pub fn create_line(start: [f64; 3], end: [f64; 3]) -> Self {
        let dir = FMathd::sub3(end, start);
        let p1 = FMathd::add3(start, FMathd::scale3(dir, 0.33));
        let p2 = FMathd::add3(start, FMathd::scale3(dir, 0.66));
        Self {
            anchors: vec![
                FPolyBezierAnchor3d {
                    in_handle: start,
                    anchor: start,
                    out_handle: p1,
                },
                FPolyBezierAnchor3d {
                    in_handle: p2,
                    anchor: end,
                    out_handle: end,
                },
            ],
            closed: false,
        }
    }

    /// Return the number of cubic Bezier segments in the spline.
    pub fn num_segments(&self) -> usize {
        if self.anchors.len() < 2 {
            0
        } else if self.closed {
            self.anchors.len()
        } else {
            self.anchors.len() - 1
        }
    }

    /// Evaluate position at normalized parameter `t` in `[0, num_segments]`.
    pub fn evaluate(&self, parameter: f64) -> [f64; 3] {
        let segs = self.num_segments();
        if segs == 0 {
            return self.anchors.first().map_or([0.0; 3], |a| a.anchor);
        }
        let clamped = parameter.clamp(0.0, segs as f64);
        let seg_idx = (clamped.floor() as usize).min(segs - 1);
        let u = (clamped - seg_idx as f64).clamp(0.0, 1.0);
        let a = &self.anchors[seg_idx];
        let b = &self.anchors[(seg_idx + 1) % self.anchors.len()];
        eval_cubic(a.anchor, a.out_handle, b.in_handle, b.anchor, u)
    }

    /// Evaluate first derivative (tangent vector) at `parameter`.
    pub fn evaluate_derivative(&self, parameter: f64) -> [f64; 3] {
        let segs = self.num_segments();
        if segs == 0 {
            return [0.0; 3];
        }
        let clamped = parameter.clamp(0.0, segs as f64);
        let seg_idx = (clamped.floor() as usize).min(segs - 1);
        let u = (clamped - seg_idx as f64).clamp(0.0, 1.0);
        let a = &self.anchors[seg_idx];
        let b = &self.anchors[(seg_idx + 1) % self.anchors.len()];
        eval_cubic_deriv(a.anchor, a.out_handle, b.in_handle, b.anchor, u)
    }

    /// Approximate total arc length using `subdivisions_per_segment` linear chords per segment.
    pub fn approximate_length(&self, subdivisions_per_segment: usize) -> f64 {
        let segs = self.num_segments();
        if segs == 0 {
            return 0.0;
        }
        let steps = (segs * subdivisions_per_segment.max(4)).max(4);
        let mut prev = self.evaluate(0.0);
        let mut total = 0.0;
        for i in 1..=steps {
            let t = (i as f64 / steps as f64) * segs as f64;
            let cur = self.evaluate(t);
            total += FMathd::dist3(prev, cur);
            prev = cur;
        }
        total
    }
}

/// Evaluate cubic Bezier curve `B(u)` for control points `(p0, p1, p2, p3)`.
fn eval_cubic(p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], p3: [f64; 3], u: f64) -> [f64; 3] {
    let v = 1.0 - u;
    let w0 = v * v * v;
    let w1 = 3.0 * v * v * u;
    let w2 = 3.0 * v * u * u;
    let w3 = u * u * u;
    [
        w0 * p0[0] + w1 * p1[0] + w2 * p2[0] + w3 * p3[0],
        w0 * p0[1] + w1 * p1[1] + w2 * p2[1] + w3 * p3[1],
        w0 * p0[2] + w1 * p1[2] + w2 * p2[2] + w3 * p3[2],
    ]
}

/// Evaluate cubic Bezier first derivative `B'(u)`.
fn eval_cubic_deriv(p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], p3: [f64; 3], u: f64) -> [f64; 3] {
    let v = 1.0 - u;
    let d0 = FMathd::sub3(p1, p0);
    let d1 = FMathd::sub3(p2, p1);
    let d2 = FMathd::sub3(p3, p2);
    let w0 = 3.0 * v * v;
    let w1 = 6.0 * v * u;
    let w2 = 3.0 * u * u;
    [
        w0 * d0[0] + w1 * d1[0] + w2 * d2[0],
        w0 * d0[1] + w1 * d1[1] + w2 * d2[1],
        w0 * d0[2] + w1 * d1[2] + w2 * d2[2],
    ]
}

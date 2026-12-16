use crate::movie_scene_channel::{FFrameNumber, FFrameTime};

/// Closed frame interval for a cached curve piece matching UE 6 FCachedInterpolationRange.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FCachedInterpolationRange {
    pub start: FFrameNumber,
    pub end: FFrameNumber,
}

impl FCachedInterpolationRange {
    /// Construct an empty invalid range matching UE 6 FCachedInterpolationRange::Empty.
    pub fn empty() -> Self {
        Self {
            start: FFrameNumber(0),
            end: FFrameNumber(-1),
        }
    }

    /// Construct a finite range `[start, end]`.
    pub fn finite(start: FFrameNumber, end: FFrameNumber) -> Self {
        Self { start, end }
    }

    /// Return true when `time` falls within `[start, end]`.
    pub fn contains(&self, time: FFrameTime) -> bool {
        let t = time.as_decimal();
        t >= self.start.0 as f64 && t <= self.end.0 as f64
    }
}

/// Value min/max extrema tracker matching UE 6 FInterpolationExtents.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FInterpolationExtents {
    pub min_value: f64,
    pub max_value: f64,
    pub min_value_time: FFrameTime,
    pub max_value_time: FFrameTime,
}

impl Default for FInterpolationExtents {
    /// Initialize inverted sentinel extents matching UE 6 FInterpolationExtents.
    fn default() -> Self {
        Self {
            min_value: f64::MAX,
            max_value: f64::MIN,
            min_value_time: FFrameTime::default(),
            max_value_time: FFrameTime::default(),
        }
    }
}

impl FInterpolationExtents {
    /// Return true when at least one sample has been recorded.
    pub fn is_valid(&self) -> bool {
        self.min_value != f64::MAX && self.max_value != f64::MIN
    }

    /// Incorporate sample `(value, time)` into the tracked min/max bounds.
    pub fn add_point(&mut self, value: f64, time: FFrameTime) {
        if value < self.min_value {
            self.min_value = value;
            self.min_value_time = time;
        }
        if value > self.max_value {
            self.max_value = value;
            self.max_value_time = time;
        }
    }

    /// Merge another extents range into `self`.
    pub fn combine(&mut self, other: &Self) {
        if other.is_valid() {
            self.add_point(other.min_value, other.min_value_time);
            self.add_point(other.max_value, other.max_value_time);
        }
    }
}

/// Analytic polynomial curve segment matching UE 6 FCachedInterpolation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FCachedInterpolationKind {
    Constant {
        value: f64,
    },
    Linear {
        origin: f64,
        slope: f64,
    },
    Cubic {
        a: f64,
        b: f64,
        c: f64,
        d: f64,
    },
    Quartic {
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        e: f64,
    },
}

/// Cached analytic interpolation piece over a frame range matching UE 6 FCachedInterpolation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FCachedInterpolation {
    pub range: FCachedInterpolationRange,
    pub kind: FCachedInterpolationKind,
}

impl FCachedInterpolation {
    /// Evaluate polynomial at `time` relative to `range.start`.
    pub fn evaluate(&self, time: FFrameTime) -> f64 {
        let dt = time.as_decimal() - self.range.start.0 as f64;
        match self.kind {
            FCachedInterpolationKind::Constant { value } => value,
            FCachedInterpolationKind::Linear { origin, slope } => origin + slope * dt,
            FCachedInterpolationKind::Cubic { a, b, c, d } => ((a * dt + b) * dt + c) * dt + d,
            FCachedInterpolationKind::Quartic { a, b, c, d, e } => {
                (((a * dt + b) * dt + c) * dt + d) * dt + e
            }
        }
    }

    /// Compute analytic derivative piece matching UE 6 FCachedInterpolation::ComputeDerivative.
    pub fn compute_derivative(&self) -> Self {
        let kind = match self.kind {
            FCachedInterpolationKind::Constant { .. } => {
                FCachedInterpolationKind::Constant { value: 0.0 }
            }
            FCachedInterpolationKind::Linear { slope, .. } => {
                FCachedInterpolationKind::Constant { value: slope }
            }
            FCachedInterpolationKind::Cubic { a, b, c, .. } => FCachedInterpolationKind::Cubic {
                a: 0.0,
                b: 3.0 * a,
                c: 2.0 * b,
                d: c,
            },
            FCachedInterpolationKind::Quartic { a, b, c, d, .. } => {
                FCachedInterpolationKind::Cubic {
                    a: 4.0 * a,
                    b: 3.0 * b,
                    c: 2.0 * c,
                    d,
                }
            }
        };
        Self {
            range: self.range,
            kind,
        }
    }

    /// Compute analytic antiderivative piece offset by `integral_offset`.
    pub fn compute_integral(&self, integral_offset: f64) -> Self {
        let kind = match self.kind {
            FCachedInterpolationKind::Constant { value } => FCachedInterpolationKind::Linear {
                origin: integral_offset,
                slope: value,
            },
            FCachedInterpolationKind::Linear { origin, slope } => FCachedInterpolationKind::Cubic {
                a: 0.0,
                b: 0.5 * slope,
                c: origin,
                d: integral_offset,
            },
            FCachedInterpolationKind::Cubic { a, b, c, d } => FCachedInterpolationKind::Quartic {
                a: a / 4.0,
                b: b / 3.0,
                c: c / 2.0,
                d,
                e: integral_offset,
            },
            FCachedInterpolationKind::Quartic { e, .. } => FCachedInterpolationKind::Constant {
                value: e + integral_offset,
            },
        };
        Self {
            range: self.range,
            kind,
        }
    }

    /// Offset output values by `amount`.
    pub fn offset(&mut self, amount: f64) {
        match &mut self.kind {
            FCachedInterpolationKind::Constant { value } => *value += amount,
            FCachedInterpolationKind::Linear { origin, .. } => *origin += amount,
            FCachedInterpolationKind::Cubic { d, .. } => *d += amount,
            FCachedInterpolationKind::Quartic { e, .. } => *e += amount,
        }
    }
}

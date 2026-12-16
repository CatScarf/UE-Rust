use crate::movie_scene_channel::{FFrameNumber, FFrameRate, FFrameTime};

/// Closed-open discrete frame range `[lower, upper)` matching UE 6 TRange<FFrameNumber>.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneFrameRange {
    pub lower: FFrameNumber,
    pub upper: FFrameNumber,
    pub has_lower: bool,
    pub has_upper: bool,
}

impl FMovieSceneFrameRange {
    /// Construct a bounded half-open frame range `[lower, upper)`.
    pub fn new(lower: i32, upper: i32) -> Self {
        Self {
            lower: FFrameNumber(lower),
            upper: FFrameNumber(upper),
            has_lower: true,
            has_upper: true,
        }
    }

    /// Construct an unbounded infinite frame range.
    pub fn infinite() -> Self {
        Self {
            lower: FFrameNumber(i32::MIN),
            upper: FFrameNumber(i32::MAX),
            has_lower: false,
            has_upper: false,
        }
    }

    /// Return discrete inclusive/exclusive frame length (`0` if empty or unbounded).
    pub fn size(&self) -> i32 {
        if self.has_lower && self.has_upper {
            (self.upper.0 - self.lower.0).max(0)
        } else {
            0
        }
    }

    /// Return true when `frame` lies inside this range.
    pub fn contains(&self, frame: FFrameNumber) -> bool {
        let lo_ok = !self.has_lower || frame.0 >= self.lower.0;
        let hi_ok = !self.has_upper || frame.0 < self.upper.0;
        lo_ok && hi_ok
    }

    /// Return true when `self` and `other` have a non-empty overlap.
    pub fn overlaps(&self, other: &Self) -> bool {
        let lo = if self.has_lower && other.has_lower {
            self.lower.0.max(other.lower.0)
        } else if self.has_lower {
            self.lower.0
        } else if other.has_lower {
            other.lower.0
        } else {
            i32::MIN
        };
        let hi = if self.has_upper && other.has_upper {
            self.upper.0.min(other.upper.0)
        } else if self.has_upper {
            self.upper.0
        } else if other.has_upper {
            other.upper.0
        } else {
            i32::MAX
        };
        lo < hi
    }
}

/// Convert a frame time from `source_rate` to `dest_rate` matching UE 6 FFrameRate::TransformTime.
pub fn transform_time(
    time: FFrameTime,
    source_rate: FFrameRate,
    dest_rate: FFrameRate,
) -> FFrameTime {
    let seconds = source_rate.as_seconds(time);
    dest_rate.as_frame_time(seconds)
}

/// Clamp `time` into `range` matching UE 6 UE::MovieScene::ClampToDiscreteRange.
pub fn clamp_to_discrete_range(time: FFrameTime, range: FMovieSceneFrameRange) -> FFrameTime {
    let mut t = time.as_decimal();
    if range.has_lower {
        t = t.max(range.lower.0 as f64);
    }
    if range.has_upper {
        t = t.min((range.upper.0 - 1).max(range.lower.0) as f64);
    }
    FFrameTime::from_decimal(t)
}

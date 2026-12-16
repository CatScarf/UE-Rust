/// Integer frame tick matching UE 6 FFrameNumber.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FFrameNumber(pub i32);

/// Sub-frame rational tick time matching UE 6 FFrameTime.
#[derive(Debug, Default, Clone, Copy, PartialEq, PartialOrd)]
pub struct FFrameTime {
    pub frame_number: FFrameNumber,
    pub sub_frame: f32,
}

impl FFrameTime {
    /// Construct a frame time at an exact integer frame boundary.
    pub fn from_frame(frame: i32) -> Self {
        Self {
            frame_number: FFrameNumber(frame),
            sub_frame: 0.0,
        }
    }

    /// Construct a frame time from a fractional tick value.
    pub fn from_decimal(decimal: f64) -> Self {
        let floor = decimal.floor();
        Self {
            frame_number: FFrameNumber(floor as i32),
            sub_frame: (decimal - floor) as f32,
        }
    }

    /// Convert frame plus sub-frame into a continuous f64 tick coordinate.
    pub fn as_decimal(self) -> f64 {
        self.frame_number.0 as f64 + self.sub_frame as f64
    }
}

/// Rational tick resolution matching UE 6 FFrameRate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FFrameRate {
    pub numerator: i32,
    pub denominator: i32,
}

impl Default for FFrameRate {
    /// Default UE 6 Sequencer tick resolution is 24000 ticks/sec.
    fn default() -> Self {
        Self {
            numerator: 24000,
            denominator: 1,
        }
    }
}

impl FFrameRate {
    /// Convert a tick `time` into seconds.
    pub fn as_seconds(self, time: FFrameTime) -> f64 {
        if self.numerator == 0 {
            return 0.0;
        }
        time.as_decimal() * (self.denominator as f64) / (self.numerator as f64)
    }

    /// Convert `seconds` into a sub-frame FFrameTime at this rate.
    pub fn as_frame_time(self, seconds: f64) -> FFrameTime {
        if self.denominator == 0 {
            return FFrameTime::default();
        }
        FFrameTime::from_decimal(seconds * (self.numerator as f64) / (self.denominator as f64))
    }
}

/// Opaque channel key handle matching UE 6 FKeyHandle.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FKeyHandle(pub u32);

impl FKeyHandle {
    pub const INVALID: Self = Self(0);

    /// Return true when this key handle is non-zero.
    pub fn is_valid(self) -> bool {
        self.0 != 0
    }
}

/// Base channel interface matching UE 6 FMovieSceneChannel.
pub trait FMovieSceneChannel {
    /// Return the total number of keys stored in this channel.
    fn get_num_keys(&self) -> usize;

    /// Clear all keys and default value state.
    fn reset(&mut self);

    /// Offset every key time by `delta_position`.
    fn offset(&mut self, delta_position: FFrameNumber);

    /// Change tick resolution by scaling key times from `source_rate` to `dest_rate`.
    fn change_frame_resolution(&mut self, source_rate: FFrameRate, dest_rate: FFrameRate);

    /// Return all key times sorted ascending.
    fn get_key_times(&self) -> &[FFrameNumber];
}

use crate::movie_scene_channel::{FFrameNumber, FFrameTime};

/// Loop interval time warping transform matching UE 6 FMovieSceneTimeWarping.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneTimeWarping {
    pub start: FFrameNumber,
    pub end: FFrameNumber,
}

impl FMovieSceneTimeWarping {
    pub const INVALID_WARP_COUNT: u32 = u32::MAX;

    /// Return loop length in ticks.
    pub fn length(&self) -> i32 {
        (self.end.0 - self.start.0).max(0)
    }

    /// Wrap `time` into `[start, end)` and return `(warped_time, loop_index)`.
    pub fn loop_time(&self, time: FFrameTime) -> (FFrameTime, i32) {
        let len = self.length() as f64;
        if len <= 0.0 {
            return (FFrameTime::from_frame(self.start.0), 0);
        }
        let rel = time.as_decimal() - self.start.0 as f64;
        let loops = (rel / len).floor() as i32;
        let wrapped = self.start.0 as f64 + rel.rem_euclid(len);
        (FFrameTime::from_decimal(wrapped), loops)
    }
}

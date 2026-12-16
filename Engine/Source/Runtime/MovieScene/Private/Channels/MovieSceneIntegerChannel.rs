use crate::movie_scene_channel::{FFrameNumber, FFrameRate, FFrameTime, FMovieSceneChannel};
use crate::movie_scene_channel_data::FMovieSceneChannelData;
use crate::movie_scene_curve_channel_common::ERichCurveExtrapolation;

/// Integer/step-or-linear channel matching UE 6 FMovieSceneIntegerChannel.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneIntegerChannel {
    pub pre_infinity_extrap: ERichCurveExtrapolation,
    pub post_infinity_extrap: ERichCurveExtrapolation,
    pub interpolate_linear_keys: bool,
    pub data: FMovieSceneChannelData<i32>,
    pub default_value: i32,
    pub has_default_value: bool,
}

impl FMovieSceneIntegerChannel {
    /// Evaluate interpolated floating value matching UE 6 EvaluateInterp.
    pub fn evaluate_interp(&self, in_time: FFrameTime) -> Option<f64> {
        let n = self.data.times.len();
        if n == 0 {
            return self.has_default_value.then_some(self.default_value as f64);
        }
        let t = in_time.as_decimal();
        let idx = self.data.times.partition_point(|k| (k.0 as f64) <= t);
        if idx == 0 {
            return Some(self.data.values[0] as f64);
        }
        if idx >= n || !self.interpolate_linear_keys {
            return Some(self.data.values[idx - 1] as f64);
        }
        let t0 = self.data.times[idx - 1].0 as f64;
        let t1 = self.data.times[idx].0 as f64;
        let v0 = self.data.values[idx - 1] as f64;
        let v1 = self.data.values[idx] as f64;
        let alpha = if (t1 - t0).abs() <= 1e-9 {
            0.0
        } else {
            (t - t0) / (t1 - t0)
        };
        Some(v0 + (v1 - v0) * alpha)
    }

    /// Evaluate floored 64-bit integer value matching UE 6 FMovieSceneIntegerChannel::Evaluate.
    pub fn evaluate(&self, in_time: FFrameTime) -> Option<i64> {
        self.evaluate_interp(in_time).map(|v| v.floor() as i64)
    }
}

impl FMovieSceneChannel for FMovieSceneIntegerChannel {
    /// Return number of integer keys.
    fn get_num_keys(&self) -> usize {
        self.data.times.len()
    }

    /// Reset keys and default value.
    fn reset(&mut self) {
        self.data = FMovieSceneChannelData::default();
        self.has_default_value = false;
    }

    /// Offset all key times.
    fn offset(&mut self, delta_position: FFrameNumber) {
        self.data.offset(delta_position);
    }

    /// Rescale key times between tick rates.
    fn change_frame_resolution(&mut self, source_rate: FFrameRate, dest_rate: FFrameRate) {
        self.data.change_frame_resolution(source_rate, dest_rate);
    }

    /// Borrow sorted key times slice.
    fn get_key_times(&self) -> &[FFrameNumber] {
        &self.data.times
    }
}

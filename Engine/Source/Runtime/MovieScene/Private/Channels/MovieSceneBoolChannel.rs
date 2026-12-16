use crate::movie_scene_channel::{FFrameNumber, FFrameRate, FFrameTime, FMovieSceneChannel};
use crate::movie_scene_channel_data::FMovieSceneChannelData;
use crate::movie_scene_curve_channel_common::{ERichCurveExtrapolation, cycle_time};

/// Step-interpolated boolean channel matching UE 6 FMovieSceneBoolChannel.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneBoolChannel {
    pub pre_infinity_extrap: ERichCurveExtrapolation,
    pub post_infinity_extrap: ERichCurveExtrapolation,
    pub data: FMovieSceneChannelData<bool>,
    pub default_value: bool,
    pub has_default_value: bool,
}

impl FMovieSceneBoolChannel {
    /// Evaluate boolean channel at `in_time` honoring pre/post infinity extrapolation.
    pub fn evaluate(&self, in_time: FFrameTime) -> Option<bool> {
        let n = self.data.times.len();
        if n == 0 {
            return self.has_default_value.then_some(self.default_value);
        }
        let min_t = self.data.times[0].0 as f64;
        let max_t = self.data.times[n - 1].0 as f64;
        let mut t = in_time.as_decimal();
        if t < min_t {
            match self.pre_infinity_extrap {
                ERichCurveExtrapolation::None => {
                    return self.has_default_value.then_some(self.default_value);
                }
                ERichCurveExtrapolation::Constant | ERichCurveExtrapolation::Linear => {
                    return Some(self.data.values[0]);
                }
                ERichCurveExtrapolation::Cycle | ERichCurveExtrapolation::CycleWithOffset => {
                    t = cycle_time(min_t, max_t, t, false).0;
                }
                ERichCurveExtrapolation::Oscillate => {
                    t = cycle_time(min_t, max_t, t, true).0;
                }
            }
        } else if t > max_t {
            match self.post_infinity_extrap {
                ERichCurveExtrapolation::None => {
                    return self.has_default_value.then_some(self.default_value);
                }
                ERichCurveExtrapolation::Constant | ERichCurveExtrapolation::Linear => {
                    return Some(self.data.values[n - 1]);
                }
                ERichCurveExtrapolation::Cycle | ERichCurveExtrapolation::CycleWithOffset => {
                    t = cycle_time(min_t, max_t, t, false).0;
                }
                ERichCurveExtrapolation::Oscillate => {
                    t = cycle_time(min_t, max_t, t, true).0;
                }
            }
        }
        let idx = self.data.times.partition_point(|k| (k.0 as f64) <= t);
        Some(self.data.values[idx.saturating_sub(1)])
    }
}

impl FMovieSceneChannel for FMovieSceneBoolChannel {
    /// Return number of boolean keys.
    fn get_num_keys(&self) -> usize {
        self.data.times.len()
    }

    /// Clear keys and default state.
    fn reset(&mut self) {
        self.data = FMovieSceneChannelData::default();
        self.has_default_value = false;
    }

    /// Shift all key times by `delta_position`.
    fn offset(&mut self, delta_position: FFrameNumber) {
        self.data.offset(delta_position);
    }

    /// Convert key times between tick resolutions.
    fn change_frame_resolution(&mut self, source_rate: FFrameRate, dest_rate: FFrameRate) {
        self.data.change_frame_resolution(source_rate, dest_rate);
    }

    /// Borrow sorted key times slice.
    fn get_key_times(&self) -> &[FFrameNumber] {
        &self.data.times
    }
}

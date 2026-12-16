use crate::movie_scene_channel::{FFrameNumber, FFrameRate, FFrameTime, FMovieSceneChannel};
use crate::movie_scene_channel_data::FMovieSceneChannelData;
use crate::movie_scene_curve_channel_common::ERichCurveExtrapolation;

/// Step-interpolated byte/enum channel matching UE 6 FMovieSceneByteChannel.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneByteChannel {
    pub pre_infinity_extrap: ERichCurveExtrapolation,
    pub post_infinity_extrap: ERichCurveExtrapolation,
    pub data: FMovieSceneChannelData<u8>,
    pub default_value: u8,
    pub has_default_value: bool,
    pub enum_name: String,
}

impl FMovieSceneByteChannel {
    /// Evaluate byte/enum value at `in_time`.
    pub fn evaluate(&self, in_time: FFrameTime) -> Option<u8> {
        if self.data.times.is_empty() {
            return self.has_default_value.then_some(self.default_value);
        }
        let t = in_time.as_decimal();
        if t < self.data.times[0].0 as f64
            && self.pre_infinity_extrap == ERichCurveExtrapolation::None
        {
            return self.has_default_value.then_some(self.default_value);
        }
        let idx = self.data.times.partition_point(|k| (k.0 as f64) <= t);
        Some(self.data.values[idx.saturating_sub(1)])
    }
}

impl FMovieSceneChannel for FMovieSceneByteChannel {
    /// Return number of byte keys.
    fn get_num_keys(&self) -> usize {
        self.data.times.len()
    }

    /// Reset keys and default value.
    fn reset(&mut self) {
        self.data = FMovieSceneChannelData::default();
        self.has_default_value = false;
    }

    /// Shift key times by `delta_position`.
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

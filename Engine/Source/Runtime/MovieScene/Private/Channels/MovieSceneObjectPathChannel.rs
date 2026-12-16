use crate::movie_scene_channel::{FFrameNumber, FFrameRate, FFrameTime, FMovieSceneChannel};
use crate::movie_scene_channel_data::FMovieSceneChannelData;

/// Object reference keyframe channel matching UE 6 FMovieSceneObjectPathChannel.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneObjectPathChannel {
    pub property_class_name: String,
    pub data: FMovieSceneChannelData<String>,
    pub default_value: Option<String>,
}

impl FMovieSceneObjectPathChannel {
    /// Evaluate the active object path string at `in_time`.
    pub fn evaluate(&self, in_time: FFrameTime) -> Option<&str> {
        if self.data.times.is_empty() {
            return self.default_value.as_deref();
        }
        let t = in_time.as_decimal();
        let idx = self.data.times.partition_point(|k| (k.0 as f64) <= t);
        Some(self.data.values[idx.saturating_sub(1)].as_str())
    }
}

impl FMovieSceneChannel for FMovieSceneObjectPathChannel {
    /// Return number of object path keys.
    fn get_num_keys(&self) -> usize {
        self.data.times.len()
    }

    /// Clear keys and default path.
    fn reset(&mut self) {
        self.data = FMovieSceneChannelData::default();
        self.default_value = None;
    }

    /// Offset key times.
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

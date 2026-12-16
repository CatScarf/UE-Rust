use crate::movie_scene_channel::{FFrameNumber, FFrameRate, FFrameTime, FMovieSceneChannel};
use crate::movie_scene_channel_data::FMovieSceneChannelData;

/// Discrete audio trigger key channel matching UE 6 FMovieSceneAudioTriggerChannel.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneAudioTriggerChannel {
    pub data: FMovieSceneChannelData<bool>,
}

impl FMovieSceneAudioTriggerChannel {
    /// Return true when at least one trigger key falls within `(prev_time, curr_time]`.
    pub fn evaluate_trigger(&self, prev_time: FFrameTime, curr_time: FFrameTime) -> bool {
        let lo = prev_time.as_decimal();
        let hi = curr_time.as_decimal();
        self.data
            .times
            .iter()
            .zip(self.data.values.iter())
            .any(|(t, &active)| active && (t.0 as f64) > lo && (t.0 as f64) <= hi)
    }
}

impl FMovieSceneChannel for FMovieSceneAudioTriggerChannel {
    /// Return number of audio trigger keys.
    fn get_num_keys(&self) -> usize {
        self.data.times.len()
    }

    /// Clear all trigger keys.
    fn reset(&mut self) {
        self.data = FMovieSceneChannelData::default();
    }

    /// Shift trigger key times.
    fn offset(&mut self, delta_position: FFrameNumber) {
        self.data.offset(delta_position);
    }

    /// Rescale trigger key times between tick rates.
    fn change_frame_resolution(&mut self, source_rate: FFrameRate, dest_rate: FFrameRate) {
        self.data.change_frame_resolution(source_rate, dest_rate);
    }

    /// Borrow sorted key times slice.
    fn get_key_times(&self) -> &[FFrameNumber] {
        &self.data.times
    }
}

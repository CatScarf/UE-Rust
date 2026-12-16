use crate::movie_scene_channel::FFrameNumber;
use crate::movie_scene_channel_data::FMovieSceneChannelData;

/// Channel editing helpers for batch key shifting and range deletion matching UE 6 MovieSceneChannelEditingHelpers.
pub struct FMovieSceneChannelEditingHelpers;

impl FMovieSceneChannelEditingHelpers {
    /// Delete all keys inside `[start, end)` and return number of removed keys.
    pub fn delete_keys_in_range<T: Clone>(
        data: &mut FMovieSceneChannelData<T>,
        start: FFrameNumber,
        end: FFrameNumber,
    ) -> usize {
        let mut removed = 0usize;
        let mut keep_idx = Vec::with_capacity(data.times.len());
        for (idx, t) in data.times.iter().enumerate() {
            if t.0 >= start.0 && t.0 < end.0 {
                removed += 1;
            } else {
                keep_idx.push(idx);
            }
        }
        data.times = keep_idx.iter().map(|&i| data.times[i]).collect();
        data.values = keep_idx.iter().map(|&i| data.values[i].clone()).collect();
        data.handles = keep_idx.iter().map(|&i| data.handles[i]).collect();
        removed
    }
}

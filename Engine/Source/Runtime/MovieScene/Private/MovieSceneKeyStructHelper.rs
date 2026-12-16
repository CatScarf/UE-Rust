use crate::movie_scene_channel::FFrameNumber;

/// Helper unifying multi-channel keyframe edits at a single frame matching UE 6 FMovieSceneKeyStructHelper.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneKeyStructHelper {
    pub starting_time: Option<FFrameNumber>,
    pub channel_indices: Vec<usize>,
}

impl FMovieSceneKeyStructHelper {
    /// Record a channel index and update the earliest unified key time.
    pub fn add_channel(&mut self, channel_index: usize, key_time: Option<FFrameNumber>) {
        self.channel_indices.push(channel_index);
        if let Some(t) = key_time {
            self.starting_time = Some(match self.starting_time {
                Some(prev) => prev.min(t),
                None => t,
            });
        }
    }
}

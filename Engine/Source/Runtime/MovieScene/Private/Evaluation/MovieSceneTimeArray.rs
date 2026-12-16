use crate::movie_scene_channel::FFrameTime;

/// Time-stamped value entry matching UE 6 TMovieSceneTimeArrayEntry.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneTimeArrayEntry<T> {
    pub datum: T,
    pub root_time: FFrameTime,
}

/// Ordered time-indexed sample array matching UE 6 TMovieSceneTimeArray.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneTimeArray<T> {
    pub entries: Vec<FMovieSceneTimeArrayEntry<T>>,
}

impl<T> FMovieSceneTimeArray<T> {
    /// Append a timestamped entry and keep entries sorted by `root_time`.
    pub fn add(&mut self, root_time: FFrameTime, datum: T) {
        let pos = self
            .entries
            .partition_point(|e| e.root_time.as_decimal() <= root_time.as_decimal());
        self.entries
            .insert(pos, FMovieSceneTimeArrayEntry { datum, root_time });
    }
}

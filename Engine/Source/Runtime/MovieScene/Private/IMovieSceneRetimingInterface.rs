use crate::movie_scene_channel::FFrameNumber;

/// Timeline retiming interface matching UE 6 IMovieSceneRetimingInterface.
pub trait IMovieSceneRetimingInterface {
    /// Scale section or key times around `origin` by `dilation_factor`.
    fn dilate_time(&mut self, origin: FFrameNumber, dilation_factor: f64);
}

/// Tick throttling interval configuration matching UE 6 FMovieSceneSequenceTickInterval.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FMovieSceneSequenceTickInterval {
    pub tick_interval_seconds: f32,
    pub evaluation_budget_microseconds: f32,
    pub tick_when_paused: bool,
    pub allow_rounding: bool,
}

impl FMovieSceneSequenceTickInterval {
    /// Return true when tick rate throttling is active.
    pub fn is_throttled(&self) -> bool {
        self.tick_interval_seconds > 0.0
    }
}

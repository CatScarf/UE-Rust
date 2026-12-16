/// Module initialization state matching UE 6 FMovieSceneModule.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneModule {
    pub initialized: bool,
}

impl FMovieSceneModule {
    /// Mark the MovieScene runtime module as started.
    pub fn startup_module(&mut self) {
        self.initialized = true;
    }

    /// Mark the MovieScene runtime module as shut down.
    pub fn shutdown_module(&mut self) {
        self.initialized = false;
    }
}

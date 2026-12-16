use crate::movie_scene_channel::FFrameTime;

/// Single interrogated scalar/vector sample matching UE 6 FInterrogationKey result.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneInterrogationSample {
    pub time: FFrameTime,
    pub channel_name: String,
    pub values: Vec<f64>,
}

/// Offline template interrogation accumulator matching UE 6 FMovieSceneInterrogationData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneInterrogationData {
    pub samples: Vec<FMovieSceneInterrogationSample>,
}

impl FMovieSceneInterrogationData {
    /// Record an interrogated value sample at `time`.
    pub fn add_sample(
        &mut self,
        time: FFrameTime,
        channel_name: impl Into<String>,
        values: Vec<f64>,
    ) {
        self.samples.push(FMovieSceneInterrogationSample {
            time,
            channel_name: channel_name.into(),
            values,
        });
    }

    /// Clear all recorded interrogation samples.
    pub fn reset(&mut self) {
        self.samples.clear();
    }
}

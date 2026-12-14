use super::FMovieSceneFloatChannel;

#[derive(Clone, Debug)]
pub struct FMovieSceneDoubleChannel(FMovieSceneFloatChannel);

impl FMovieSceneDoubleChannel {
    /// Decode a native transform channel with double ordinates and single precision tangents.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        FMovieSceneFloatChannel::decode(bytes, true)
            .map(Self)
            .map_err(|e| format!("Double channel: {e}"))
    }

    /// Return the authored frame rate used by this channel.
    pub fn tick_resolution(&self) -> [i32; 2] {
        self.0.tick_resolution
    }

    /// Evaluate at fractional sequence time without quantizing the resulting coordinate.
    pub fn evaluate(&self, frame: f64) -> Result<Option<f64>, String> {
        self.0
            .evaluate(frame)
            .map_err(|e| format!("Double channel at {frame}: {e}"))
    }
}

/// Interface for mixer-backed audio generator sources.
pub trait IAudioMixerGeneratorSource {
    /// Start playing the generator source.
    fn play(&mut self);
    /// Stop playing the generator source.
    fn stop(&mut self);
    /// Return whether the generator source has finished producing audio.
    fn is_done(&mut self) -> bool;
}

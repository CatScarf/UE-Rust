use crate::generator_source::IAudioMixerGeneratorSource;

/// Mixer-side operations needed by a generator source.
pub trait IGeneratorSourceManager {
    /// Allocate a generator source and return its identifier.
    fn allocate_generator_source(&mut self) -> i32;
    /// Release a generator source identifier.
    fn free_generator_source(&mut self, source_id: i32);
    /// Start a generator source.
    fn play_generator_source(&mut self, source_id: i32);
    /// Stop a generator source.
    fn stop_generator_source(&mut self, source_id: i32);
    /// Return whether a generator source has finished.
    fn is_generator_source_done(&mut self, source_id: i32) -> bool;
}

/// Owner of one mixer generator source.
pub struct FAudioMixerGeneratorSource<M: IGeneratorSourceManager> {
    mixer_device: M,
    source_id: i32,
}

impl<M: IGeneratorSourceManager> FAudioMixerGeneratorSource<M> {
    /// Allocate a source from the supplied mixer manager.
    pub fn new(mut mixer_device: M) -> Self {
        let source_id = mixer_device.allocate_generator_source();
        Self {
            mixer_device,
            source_id,
        }
    }

    /// Start the generator source when a source id is allocated.
    pub fn play(&mut self) {
        if self.source_id != -1 {
            self.mixer_device.play_generator_source(self.source_id);
        }
    }

    /// Stop the generator source when a source id is allocated.
    pub fn stop(&mut self) {
        if self.source_id != -1 {
            self.mixer_device.stop_generator_source(self.source_id);
        }
    }

    /// Return whether the generator source is done or unallocated.
    pub fn is_done(&mut self) -> bool {
        if self.source_id != -1 {
            return self.mixer_device.is_generator_source_done(self.source_id);
        }
        true
    }

    /// Return the allocated source identifier.
    pub fn get_source_id(&self) -> i32 {
        self.source_id
    }
}

impl<M: IGeneratorSourceManager> IAudioMixerGeneratorSource for FAudioMixerGeneratorSource<M> {
    /// Start the generator source.
    fn play(&mut self) {
        FAudioMixerGeneratorSource::play(self);
    }

    /// Stop the generator source.
    fn stop(&mut self) {
        FAudioMixerGeneratorSource::stop(self);
    }

    /// Return whether the generator source is done.
    fn is_done(&mut self) -> bool {
        FAudioMixerGeneratorSource::is_done(self)
    }
}

impl<M: IGeneratorSourceManager> Drop for FAudioMixerGeneratorSource<M> {
    /// Release the allocated source identifier.
    fn drop(&mut self) {
        if self.source_id != -1 {
            self.mixer_device.free_generator_source(self.source_id);
        }
    }
}

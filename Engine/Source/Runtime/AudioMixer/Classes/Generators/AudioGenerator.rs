use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

static GENERATOR_DELEGATE_ID: AtomicU32 = AtomicU32::new(0);

/// Handle returned when registering an audio generator delegate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FAudioGeneratorHandle {
    pub id: i32,
}

impl Default for FAudioGeneratorHandle {
    /// Create a handle with an invalid identifier.
    fn default() -> Self {
        Self::invalid()
    }
}

impl FAudioGeneratorHandle {
    /// Create a handle with an invalid identifier.
    pub fn invalid() -> Self {
        Self { id: -1 }
    }
}

/// Delegate invoked when generated audio becomes available.
pub type FOnAudioGenerate = Box<dyn Fn(&[f32]) + Send + 'static>;

/// Game-side generator object with registered audio callbacks.
pub struct UAudioGenerator {
    sample_rate: i32,
    num_channels: i32,
    on_generated_map: Mutex<BTreeMap<u32, FOnAudioGenerate>>,
}

impl Default for UAudioGenerator {
    /// Create an empty generator.
    fn default() -> Self {
        Self {
            sample_rate: 0,
            num_channels: 0,
            on_generated_map: Mutex::new(BTreeMap::new()),
        }
    }
}

impl UAudioGenerator {
    /// Create an empty generator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the generator sample rate.
    pub fn get_sample_rate(&self) -> i32 {
        self.sample_rate
    }

    /// Return the generator channel count.
    pub fn get_num_channels(&self) -> i32 {
        self.num_channels
    }

    /// Register a delegate and return its handle.
    pub fn add_generator_delegate<F: Fn(&[f32]) + Send + 'static>(
        &self,
        in_function: F,
    ) -> FAudioGeneratorHandle {
        let new_handle = FAudioGeneratorHandle {
            id: GENERATOR_DELEGATE_ID.fetch_add(1, Ordering::Relaxed) as i32,
        };
        let mut map = self
            .on_generated_map
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        map.insert(new_handle.id as u32, Box::new(in_function));
        new_handle
    }

    /// Remove a previously registered delegate.
    pub fn remove_generator_delegate(&self, in_handle: FAudioGeneratorHandle) {
        let mut map = self
            .on_generated_map
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        map.remove(&(in_handle.id as u32));
    }

    /// Set the generator sample rate and channel count.
    pub fn init(&mut self, in_sample_rate: i32, in_num_channels: i32) {
        self.sample_rate = in_sample_rate;
        self.num_channels = in_num_channels;
    }

    /// Deliver generated audio to every registered delegate.
    pub fn on_generated_audio(&self, in_audio: &[f32]) {
        let map = self
            .on_generated_map
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        for callback in map.values() {
            callback(in_audio);
        }
    }
}

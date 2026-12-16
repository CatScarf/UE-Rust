use signal_processing::audio_buffer_lifetime::audio_buffer_memory;

/// Module dependencies loaded during `FAudioMixerModule::StartupModule`.
pub const AUDIO_MIXER_REQUIRED_MODULES: [&str; 2] = ["AudioMixerCore", "SignalProcessing"];

/// Opaque handle representing the `OnAudioDeviceCreated` delegate registration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FAudioMixerDelegateHandle(pub u64);

/// AudioMixer module lifecycle manager matching UE `FAudioMixerModule`.
#[derive(Clone, Debug, Default)]
pub struct FAudioMixerModule {
    pub loaded_modules: Vec<&'static str>,
    pub default_device_factory_registered: bool,
    pub device_created_handle: Option<FAudioMixerDelegateHandle>,
    pub post_render_hooked_devices: Vec<u32>,
    pub total_pool_reclaims_triggered: u64,
    next_handle_id: u64,
}

impl FAudioMixerModule {
    /// Load prerequisite modules, install default mixer factory, and register device creation hook (`StartupModule`).
    pub fn startup_module(&mut self) {
        if self.device_created_handle.is_some() {
            return;
        }
        self.loaded_modules = AUDIO_MIXER_REQUIRED_MODULES.to_vec();
        self.default_device_factory_registered = true;
        self.next_handle_id += 1;
        self.device_created_handle = Some(FAudioMixerDelegateHandle(self.next_handle_id));
    }

    /// Attach post-render buffer-pool reclaim hook for a newly created audio device (`OnAudioDeviceCreated`).
    pub fn on_audio_device_created(&mut self, device_id: u32) {
        if self.device_created_handle.is_none() {
            return;
        }
        if !self.post_render_hooked_devices.contains(&device_id) {
            self.post_render_hooked_devices.push(device_id);
        }
    }

    /// Execute the post-render callback triggering `AudioBufferMemory::ReclaimPoolIfDue`.
    pub fn on_audio_device_post_render(&mut self, device_id: u32) -> i64 {
        if !self.post_render_hooked_devices.contains(&device_id) {
            return 0;
        }
        self.total_pool_reclaims_triggered += 1;
        audio_buffer_memory::reclaim_pool()
    }

    /// Unregister the `OnAudioDeviceCreated` delegate matching `ShutdownModule`.
    pub fn shutdown_module(&mut self) {
        self.device_created_handle = None;
        self.post_render_hooked_devices.clear();
        self.default_device_factory_registered = false;
    }
}

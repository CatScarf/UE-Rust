use hashbrown::HashMap;

/// Default procedural buffer callback length matching UE `DEFAULT_PROCEDURAL_SOUNDWAVE_BUFFER_SIZE`.
pub const DEFAULT_SYNTH_BUFFER_LENGTH: i32 = 1024;

/// Fade curve shapes matching UE `EAudioFaderCurve`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ESynthFaderCurve {
    #[default]
    Linear,
    Logarithmic,
    SCurve,
    Sin,
}

/// Audio modulation destination slots matching UE `EModulationDestination`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ESynthModulationDestination {
    Volume,
    Pitch,
    Lowpass,
    Highpass,
}

/// Modulation routing mode matching UE `EModulationRouting`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ESynthModulationRouting {
    Disable,
    #[default]
    Inherit,
    Override,
    Union,
}

/// Listener interface receiving generated synth buffers matching UE `IAudioBufferListener`.
pub trait IAudioBufferListener {
    /// Invoked whenever a synth produces an interleaved float audio block.
    fn on_generated_buffer(&mut self, audio_buffer: &[f32], num_channels: i32);
}

/// Initialization parameters passed to `ISoundGenerator` factories.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSoundGeneratorInitParams {
    pub sample_rate: f32,
    pub audio_device_id: u32,
    pub num_channels: i32,
    pub num_frames_per_callback: i32,
    pub instance_id: u64,
}

/// Procedural float audio generator matching UE `ISoundGenerator`.
pub trait ISoundGenerator {
    /// Fill `out_audio` with interleaved float samples and return sample count written.
    fn on_generate_audio(&mut self, out_audio: &mut [f32]) -> usize;

    /// Optional callback invoked when playback starts.
    fn on_begin_generate(&mut self) {}

    /// Optional callback invoked when playback finishes.
    fn on_end_generate(&mut self) {}

    /// Return whether the generator has finished producing audio.
    fn is_finished(&self) -> bool {
        false
    }
}

/// Submix send entry on `USynthComponent`.
#[derive(Clone, Debug, PartialEq)]
pub struct FSynthSubmixSend {
    pub submix_name: String,
    pub send_level: f32,
}

/// Bus send entry (pre- or post-effect) on `USynthComponent`.
#[derive(Clone, Debug, PartialEq)]
pub struct FSynthBusSend {
    pub bus_name: String,
    pub send_level: f32,
}

/// Active fade ramp tracked by `USynthComponent`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSynthFadeState {
    pub start_volume: f32,
    pub target_volume: f32,
    pub duration_seconds: f32,
    pub elapsed_seconds: f32,
    pub curve: ESynthFaderCurve,
    pub stop_on_complete: bool,
}

impl FSynthFadeState {
    /// Advance the fade by `dt` seconds and return the interpolated volume multiplier.
    pub fn advance(&mut self, dt: f32) -> f32 {
        self.elapsed_seconds += dt.max(0.0);
        let t = if self.duration_seconds <= 0.0 {
            1.0
        } else {
            (self.elapsed_seconds / self.duration_seconds).clamp(0.0, 1.0)
        };
        let shaped = match self.curve {
            ESynthFaderCurve::Linear => t,
            ESynthFaderCurve::Logarithmic => (1.0 + 9.0 * t).log10(),
            ESynthFaderCurve::SCurve => t * t * (3.0 - 2.0 * t),
            ESynthFaderCurve::Sin => (t * std::f32::consts::FRAC_PI_2).sin(),
        };
        self.start_volume + (self.target_volume - self.start_volume) * shaped
    }

    /// Return whether the fade reached its target duration.
    pub fn is_complete(&self) -> bool {
        self.duration_seconds <= 0.0 || self.elapsed_seconds >= self.duration_seconds
    }
}

/// Procedural sound wave facade matching UE `USynthSound`.
#[derive(Clone, Debug)]
pub struct USynthSound {
    pub num_channels: i32,
    pub sample_rate: i32,
    pub num_samples_per_callback: i32,
    pub b_can_process_async: bool,
    pub b_looping: bool,
    pub b_enable_bus_sends: bool,
    pub b_enable_base_submix: bool,
    pub b_enable_submix_sends: bool,
    pub sound_submix: Option<String>,
    pub submix_sends: Vec<FSynthSubmixSend>,
    pub pre_effect_bus_sends: Vec<FSynthBusSend>,
    pub post_effect_bus_sends: Vec<FSynthBusSend>,
}

impl Default for USynthSound {
    /// Create a default `USynthSound` matching UE 6 initialization defaults.
    fn default() -> Self {
        Self {
            num_channels: 2,
            sample_rate: 48_000,
            num_samples_per_callback: DEFAULT_SYNTH_BUFFER_LENGTH,
            b_can_process_async: true,
            b_looping: true,
            b_enable_bus_sends: true,
            b_enable_base_submix: true,
            b_enable_submix_sends: true,
            sound_submix: None,
            submix_sends: Vec::new(),
            pre_effect_bus_sends: Vec::new(),
            post_effect_bus_sends: Vec::new(),
        }
    }
}

/// Modulation routing assignment for one destination.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FSynthModulationSlot {
    pub routing: ESynthModulationRouting,
    pub modulators: Vec<String>,
}

/// Runtime procedural synthesizer component matching UE 6 `USynthComponent`.
pub struct USynthComponent {
    pub b_auto_destroy: bool,
    pub b_stop_when_owner_destroyed: bool,
    pub b_allow_spatialization: bool,
    pub b_override_attenuation: bool,
    pub b_enable_bus_sends: bool,
    pub b_enable_base_submix: bool,
    pub b_enable_submix_sends: bool,
    pub b_is_ui_sound: bool,
    pub b_always_play: bool,
    pub b_low_pass_filter_enabled: bool,
    pub low_pass_filter_frequency: f32,
    pub volume_multiplier: f32,
    pub preferred_buffer_length: i32,
    pub num_channels: i32,
    pub sample_rate: i32,
    pub sound_submix: Option<String>,
    pub submix_sends: Vec<FSynthSubmixSend>,
    pub pre_effect_bus_sends: Vec<FSynthBusSend>,
    pub post_effect_bus_sends: Vec<FSynthBusSend>,
    pub synth_sound: Option<USynthSound>,
    pub b_is_initialized: bool,
    pub b_is_playing: bool,
    pub b_is_active: bool,
    pub envelope_history: Vec<f32>,
    fade_state: Option<FSynthFadeState>,
    modulation: HashMap<ESynthModulationDestination, FSynthModulationSlot>,
    generator: Option<Box<dyn ISoundGenerator>>,
}

impl Default for USynthComponent {
    /// Construct a `USynthComponent` matching UE 6 constructor defaults.
    fn default() -> Self {
        Self {
            b_auto_destroy: false,
            b_stop_when_owner_destroyed: true,
            b_allow_spatialization: false,
            b_override_attenuation: false,
            b_enable_bus_sends: true,
            b_enable_base_submix: true,
            b_enable_submix_sends: true,
            b_is_ui_sound: false,
            b_always_play: true,
            b_low_pass_filter_enabled: false,
            low_pass_filter_frequency: 20_000.0,
            volume_multiplier: 1.0,
            preferred_buffer_length: DEFAULT_SYNTH_BUFFER_LENGTH,
            num_channels: 2,
            sample_rate: 48_000,
            sound_submix: None,
            submix_sends: Vec::new(),
            pre_effect_bus_sends: Vec::new(),
            post_effect_bus_sends: Vec::new(),
            synth_sound: None,
            b_is_initialized: false,
            b_is_playing: false,
            b_is_active: false,
            envelope_history: Vec::new(),
            fade_state: None,
            modulation: HashMap::new(),
            generator: None,
        }
    }
}

impl USynthComponent {
    /// Construct a new synth component with an optional `ISoundGenerator`.
    pub fn new(num_channels: i32, generator: Option<Box<dyn ISoundGenerator>>) -> Self {
        Self {
            num_channels,
            generator,
            ..Default::default()
        }
    }

    /// Initialize synth sound configuration for `sample_rate`, clamping channels to `1..=8`.
    pub fn initialize(&mut self, sample_rate: i32) {
        if sample_rate <= 0 {
            return;
        }
        self.sample_rate = sample_rate;
        self.num_channels = self.num_channels.clamp(1, 8);
        self.synth_sound = Some(USynthSound {
            num_channels: self.num_channels,
            sample_rate,
            num_samples_per_callback: self.preferred_buffer_length.max(64),
            b_can_process_async: true,
            b_looping: true,
            b_enable_bus_sends: self.b_enable_bus_sends,
            b_enable_base_submix: self.b_enable_base_submix,
            b_enable_submix_sends: self.b_enable_submix_sends,
            sound_submix: self.sound_submix.clone(),
            submix_sends: self.submix_sends.clone(),
            pre_effect_bus_sends: self.pre_effect_bus_sends.clone(),
            post_effect_bus_sends: self.post_effect_bus_sends.clone(),
        });
        self.b_is_initialized = true;
    }

    /// Start audio generation, initializing automatically if needed.
    pub fn start(&mut self) {
        if !self.b_is_initialized {
            self.initialize(self.sample_rate);
        }
        if !self.b_is_playing {
            self.b_is_playing = true;
            self.b_is_active = true;
            if let Some(generator) = &mut self.generator {
                generator.on_begin_generate();
            }
        }
    }

    /// Stop audio generation and notify the active sound generator.
    pub fn stop(&mut self) {
        if self.b_is_playing {
            self.b_is_playing = false;
            self.b_is_active = false;
            self.fade_state = None;
            if let Some(generator) = &mut self.generator {
                generator.on_end_generate();
            }
        }
    }

    /// Return whether the synth component is currently playing.
    pub fn is_playing(&self) -> bool {
        self.b_is_playing
    }

    /// Activate the synth component matching UE `USynthComponent::Activate`.
    pub fn activate(&mut self, b_reset: bool) {
        if b_reset || !self.b_is_active {
            self.start();
        }
    }

    /// Deactivate the synth component matching UE `USynthComponent::Deactivate`.
    pub fn deactivate(&mut self) {
        if self.b_is_active {
            self.stop();
        }
    }

    /// Set the playback volume multiplier.
    pub fn set_volume_multiplier(&mut self, volume_multiplier: f32) {
        self.volume_multiplier = volume_multiplier.max(0.0);
    }

    /// Set or update a submix send level.
    pub fn set_submix_send(&mut self, submix_name: impl Into<String>, send_level: f32) {
        let name = submix_name.into();
        if let Some(existing) = self.submix_sends.iter_mut().find(|s| s.submix_name == name) {
            existing.send_level = send_level;
        } else {
            self.submix_sends.push(FSynthSubmixSend {
                submix_name: name,
                send_level,
            });
        }
    }

    /// Set or update a pre-effect audio/source bus send level.
    pub fn set_bus_send_pre_effect(&mut self, bus_name: impl Into<String>, send_level: f32) {
        let name = bus_name.into();
        if let Some(existing) = self
            .pre_effect_bus_sends
            .iter_mut()
            .find(|s| s.bus_name == name)
        {
            existing.send_level = send_level;
        } else {
            self.pre_effect_bus_sends.push(FSynthBusSend {
                bus_name: name,
                send_level,
            });
        }
    }

    /// Set or update a post-effect audio/source bus send level.
    pub fn set_bus_send_post_effect(&mut self, bus_name: impl Into<String>, send_level: f32) {
        let name = bus_name.into();
        if let Some(existing) = self
            .post_effect_bus_sends
            .iter_mut()
            .find(|s| s.bus_name == name)
        {
            existing.send_level = send_level;
        } else {
            self.post_effect_bus_sends.push(FSynthBusSend {
                bus_name: name,
                send_level,
            });
        }
    }

    /// Toggle whether audio routes only to bus sends (`!b_enable_base_submix`).
    pub fn set_output_to_bus_only(&mut self, b_output_to_bus_only: bool) {
        self.b_enable_base_submix = !b_output_to_bus_only;
        if let Some(sound) = &mut self.synth_sound {
            sound.b_enable_base_submix = self.b_enable_base_submix;
        }
    }

    /// Enable or disable the low-pass filter on the audio component.
    pub fn set_low_pass_filter_enabled(&mut self, enabled: bool) {
        self.b_low_pass_filter_enabled = enabled;
    }

    /// Set the low-pass filter cutoff frequency in Hz.
    pub fn set_low_pass_filter_frequency(&mut self, frequency_hz: f32) {
        self.low_pass_filter_frequency = frequency_hz.max(10.0);
    }

    /// Start playing with a fade-in ramp.
    pub fn fade_in(&mut self, duration_seconds: f32, target_level: f32, curve: ESynthFaderCurve) {
        self.start();
        self.fade_state = Some(FSynthFadeState {
            start_volume: 0.0,
            target_volume: target_level.max(0.0),
            duration_seconds: duration_seconds.max(0.0),
            elapsed_seconds: 0.0,
            curve,
            stop_on_complete: false,
        });
    }

    /// Fade playback out and stop once the fade completes.
    pub fn fade_out(&mut self, duration_seconds: f32, target_level: f32, curve: ESynthFaderCurve) {
        self.fade_state = Some(FSynthFadeState {
            start_volume: self.volume_multiplier,
            target_volume: target_level.max(0.0),
            duration_seconds: duration_seconds.max(0.0),
            elapsed_seconds: 0.0,
            curve,
            stop_on_complete: true,
        });
    }

    /// Smoothly adjust playback volume without stopping at completion.
    pub fn adjust_volume(
        &mut self,
        duration_seconds: f32,
        target_level: f32,
        curve: ESynthFaderCurve,
    ) {
        self.fade_state = Some(FSynthFadeState {
            start_volume: self.volume_multiplier,
            target_volume: target_level.max(0.0),
            duration_seconds: duration_seconds.max(0.0),
            elapsed_seconds: 0.0,
            curve,
            stop_on_complete: false,
        });
    }

    /// Configure modulation routing and modulators for a destination.
    pub fn set_modulation_routing(
        &mut self,
        destination: ESynthModulationDestination,
        routing: ESynthModulationRouting,
        modulators: Vec<String>,
    ) {
        self.modulation.insert(
            destination,
            FSynthModulationSlot {
                routing,
                modulators,
            },
        );
    }

    /// Retrieve currently assigned modulators for `destination`.
    pub fn get_modulators(&self, destination: ESynthModulationDestination) -> &[String] {
        self.modulation
            .get(&destination)
            .map_or(&[], |slot| slot.modulators.as_slice())
    }

    /// Render one block of float PCM audio, applying active fade, envelope tracking, and listeners.
    pub fn generate_pcm_audio(
        &mut self,
        out_audio: &mut [f32],
        listener: Option<&mut dyn IAudioBufferListener>,
    ) -> usize {
        if !self.b_is_playing || out_audio.is_empty() {
            out_audio.fill(0.0);
            return 0;
        }
        let ch = self.num_channels.max(1) as usize;
        let frames = out_audio.len() / ch;
        let dt = frames as f32 / self.sample_rate.max(1) as f32;
        if let Some(mut fade) = self.fade_state {
            self.volume_multiplier = fade.advance(dt);
            if fade.is_complete() {
                self.fade_state = None;
                if fade.stop_on_complete {
                    out_audio.fill(0.0);
                    self.stop();
                    return 0;
                }
            } else {
                self.fade_state = Some(fade);
            }
        }
        let generated = match &mut self.generator {
            Some(generator) => generator.on_generate_audio(out_audio),
            None => {
                out_audio.fill(0.0);
                0
            }
        };
        let gain = self.volume_multiplier;
        let mut peak = 0.0f32;
        for sample in out_audio.iter_mut().take(generated) {
            *sample *= gain;
            peak = peak.max(sample.abs());
        }
        if generated < out_audio.len() {
            out_audio[generated..].fill(0.0);
        }
        self.envelope_history.push(peak);
        if let Some(cb) = listener {
            cb.on_generated_buffer(&out_audio[..generated], self.num_channels);
        }
        generated
    }
}

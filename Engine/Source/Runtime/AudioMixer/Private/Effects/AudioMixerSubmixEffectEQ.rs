use crate::submix::{
    FAudioEQEffect, FAudioEffectParameters, FSoundEffectSubmix, FSoundEffectSubmixInputData,
    FSoundEffectSubmixOutputData,
};
use signal_processing::dsp;
use signal_processing::filter::{EBiquadFilter, FBiquadFilter};

const KINDA_SMALL_NUMBER: f32 = 1.0e-4;

/// One editable EQ band in a submix EQ preset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSubmixEffectEQBand {
    pub frequency: f32,
    pub bandwidth: f32,
    pub gain_db: f32,
    pub b_enabled: bool,
}

impl Default for FSubmixEffectEQBand {
    /// Initialize the band with the preset defaults.
    fn default() -> Self {
        Self {
            frequency: 500.0,
            bandwidth: 2.0,
            gain_db: 0.0,
            b_enabled: false,
        }
    }
}

/// Preset settings for the submix equalizer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FSubmixEffectSubmixEQSettings {
    pub eq_bands: Vec<FSubmixEffectEQBand>,
}

/// Equalizer chain used for one stereo pair.
#[derive(Default)]
#[allow(clippy::upper_case_acronyms)]
struct FEQ {
    b_enabled: bool,
    bands: Vec<FBiquadFilter>,
}

impl FEQ {
    /// Create a disabled-band equalizer with no filters.
    fn new() -> Self {
        Self {
            b_enabled: true,
            bands: Vec::new(),
        }
    }
}

/// Multiband equalizer submix effect.
pub struct FSubmixEffectSubmixEQ {
    filters_per_channel: Vec<FEQ>,
    scratch_in_buffer: [f32; 2],
    scratch_out_buffer: [f32; 2],
    sample_rate: f32,
    b_eq_settings_set: bool,
    pending_settings: Option<FSubmixEffectSubmixEQSettings>,
    game_thread_eq_settings: FSubmixEffectSubmixEQSettings,
    render_thread_eq_settings: FSubmixEffectSubmixEQSettings,
}

impl Default for FSubmixEffectSubmixEQ {
    /// Create an uninitialized equalizer effect.
    fn default() -> Self {
        Self {
            filters_per_channel: Vec::new(),
            scratch_in_buffer: [0.0; 2],
            scratch_out_buffer: [0.0; 2],
            sample_rate: 0.0,
            b_eq_settings_set: false,
            pending_settings: None,
            game_thread_eq_settings: FSubmixEffectSubmixEQSettings::default(),
            render_thread_eq_settings: FSubmixEffectSubmixEQSettings::default(),
        }
    }
}

impl FSubmixEffectSubmixEQ {
    /// Create an uninitialized equalizer effect.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the effect for the mixer sample rate.
    pub fn init(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.filters_per_channel.clear();
        for _ in 0..4 {
            self.filters_per_channel.push(FEQ::new());
        }
        self.b_eq_settings_set = false;
    }

    /// Replace the equalizer preset and queue a render-thread update.
    pub fn set_settings(&mut self, settings: FSubmixEffectSubmixEQSettings) {
        if is_equal(&self.game_thread_eq_settings, &settings) {
            return;
        }
        self.game_thread_eq_settings = settings;
        self.pending_settings = Some(self.game_thread_eq_settings.clone());
    }

    /// Return whether two equalizer presets are nearly identical.
    fn update_parameters(&mut self, _num_output_channels: i32) {
        let mut params_changed = false;
        if let Some(mut new_settings) = self.pending_settings.take() {
            params_changed = true;
            for band in &mut new_settings.eq_bands {
                band.frequency = clamp_frequency(band.frequency);
                band.bandwidth = clamp_bandwidth(band.bandwidth);
            }
            self.render_thread_eq_settings = new_settings;
        }
        if !params_changed && self.b_eq_settings_set {
            return;
        }
        self.b_eq_settings_set = true;
        let num_bands_in_setting = self.render_thread_eq_settings.eq_bands.len();
        for filter_index in 0..self.filters_per_channel.len() {
            let eq_filter = &mut self.filters_per_channel[filter_index];
            eq_filter.b_enabled = true;
            let num_current_bands = eq_filter.bands.len();
            if num_current_bands < num_bands_in_setting {
                for band_index in num_current_bands..num_bands_in_setting {
                    let mut filter = FBiquadFilter::new();
                    let setting = &self.render_thread_eq_settings.eq_bands[band_index];
                    filter.init(
                        self.sample_rate,
                        2,
                        EBiquadFilter::ParametricEQ,
                        setting.frequency,
                        setting.bandwidth,
                        setting.gain_db,
                    );
                    eq_filter.bands.push(filter);
                }
            } else if num_current_bands > num_bands_in_setting {
                for filter in eq_filter.bands.iter_mut().skip(num_bands_in_setting) {
                    filter.set_enabled(false);
                }
            }
            for (band_index, filter) in eq_filter
                .bands
                .iter_mut()
                .enumerate()
                .take(num_bands_in_setting)
            {
                let setting = &self.render_thread_eq_settings.eq_bands[band_index];
                filter.set_enabled(setting.b_enabled);
                filter.set_params(
                    EBiquadFilter::ParametricEQ,
                    setting.frequency,
                    setting.bandwidth,
                    setting.gain_db,
                );
            }
        }
    }

    /// Convert default audio-engine EQ parameters into four enabled bands.
    fn apply_legacy_parameters(&mut self, eq: &FAudioEQEffect) -> bool {
        let mut settings = FSubmixEffectSubmixEQSettings::default();
        for index in 0..4 {
            settings.eq_bands.push(FSubmixEffectEQBand {
                frequency: clamp_frequency(eq.frequency_center[index]),
                bandwidth: clamp_bandwidth(eq.bandwidth[index]),
                gain_db: dsp::convert_to_decibels(clamp_gain(eq.gain[index])),
                b_enabled: true,
            });
        }
        if !is_equal(&self.game_thread_eq_settings, &settings) {
            self.game_thread_eq_settings = settings;
            self.pending_settings = Some(self.game_thread_eq_settings.clone());
        }
        true
    }
}

impl FSoundEffectSubmix for FSubmixEffectSubmixEQ {
    /// Accept default EQ parameters.
    fn set_parameters(&mut self, parameters: &FAudioEffectParameters) -> bool {
        let FAudioEffectParameters::Eq(eq) = parameters else {
            return false;
        };
        self.apply_legacy_parameters(eq)
    }

    /// Accept default EQ parameters.
    fn supports_default_eq(&self) -> bool {
        true
    }

    /// Process one interleaved audio block through all stereo-pair filters.
    fn on_process_audio(
        &mut self,
        in_data: &FSoundEffectSubmixInputData,
        out_data: &mut FSoundEffectSubmixOutputData,
    ) {
        self.update_parameters(in_data.num_channels as i32);
        if self.b_eq_settings_set && !self.render_thread_eq_settings.eq_bands.is_empty() {
            let num_filters = in_data.num_channels / 2;
            for filter_index in 0..num_filters {
                let Some(eq_filter) = self.filters_per_channel.get_mut(filter_index) else {
                    continue;
                };
                if !eq_filter.b_enabled {
                    continue;
                }
                let channel_offset = filter_index * 2;
                for frame_index in 0..in_data.num_frames {
                    let sample_index = frame_index * in_data.num_channels + channel_offset;
                    if sample_index + 1 >= in_data.audio_buffer.len() {
                        break;
                    }
                    self.scratch_in_buffer[0] = in_data.audio_buffer[sample_index];
                    self.scratch_in_buffer[1] = in_data.audio_buffer[sample_index + 1];
                    for band in &mut eq_filter.bands {
                        band.process_audio_frame(
                            &self.scratch_in_buffer,
                            &mut self.scratch_out_buffer,
                        );
                        self.scratch_in_buffer = self.scratch_out_buffer;
                    }
                    if sample_index + 1 < out_data.audio_buffer.len() {
                        out_data.audio_buffer[sample_index] = self.scratch_out_buffer[0];
                        out_data.audio_buffer[sample_index + 1] = self.scratch_out_buffer[1];
                    }
                }
            }
        } else {
            let count = in_data.audio_buffer.len().min(out_data.audio_buffer.len());
            out_data.audio_buffer[..count].copy_from_slice(&in_data.audio_buffer[..count]);
        }
    }
}

/// Return whether two EQ presets use nearly identical band values.
fn is_equal(left: &FSubmixEffectSubmixEQSettings, right: &FSubmixEffectSubmixEQSettings) -> bool {
    if left.eq_bands.len() != right.eq_bands.len() {
        return false;
    }
    for (left_band, right_band) in left.eq_bands.iter().zip(&right.eq_bands) {
        if left_band.b_enabled != right_band.b_enabled
            || !nearly_equal(left_band.bandwidth, right_band.bandwidth)
            || !nearly_equal(left_band.frequency, right_band.frequency)
            || !nearly_equal(left_band.gain_db, right_band.gain_db)
        {
            return false;
        }
    }
    true
}

/// Compare two floats using the audio effect tolerance.
fn nearly_equal(left: f32, right: f32) -> bool {
    (left - right).abs() < KINDA_SMALL_NUMBER
}

/// Clamp a band gain to the supported linear range.
fn clamp_gain(gain: f32) -> f32 {
    gain.clamp(0.001, 7.94)
}

/// Clamp a band bandwidth to the supported range.
fn clamp_bandwidth(bandwidth: f32) -> f32 {
    bandwidth.clamp(0.1, 2.0)
}

/// Clamp a band center frequency to the supported range.
fn clamp_frequency(frequency: f32) -> f32 {
    frequency.clamp(20.0, 20000.0)
}

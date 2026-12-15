use crate::submix::{
    FSoundEffectSubmix, FSoundEffectSubmixInputData, FSoundEffectSubmixOutputData,
};
use signal_processing::dynamics_processor::{
    EDynamicsProcessingMode, EDynamicsProcessorChannelLinkMode, FDynamicsProcessor,
};
use signal_processing::envelope_follower::EPeakMode;

/// Dynamics processor behavior selected by a submix preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ESubmixEffectDynamicsProcessorType {
    #[default]
    Compressor,
    Limiter,
    Expander,
    Gate,
    UpwardsCompressor,
    Count,
}

/// Peak detection mode selected by a submix preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ESubmixEffectDynamicsPeakMode {
    MeanSquared,
    RootMeanSquared,
    #[default]
    Peak,
    Count,
}

/// Multi-channel key linking mode selected by a submix preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ESubmixEffectDynamicsChannelLinkMode {
    Disabled,
    #[default]
    Average,
    Peak,
    Count,
}

/// Sidechain key source selected by a submix preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ESubmixEffectDynamicsKeySource {
    #[default]
    Default,
    AudioBus,
    Submix,
    Count,
}

/// High- and low-shelf key filter settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSubmixEffectDynamicProcessorFilterSettings {
    pub b_enabled: bool,
    pub cutoff: f32,
    pub gain_db: f32,
}

impl Default for FSubmixEffectDynamicProcessorFilterSettings {
    /// Initialize the filter disabled with a 20 Hz cutoff.
    fn default() -> Self {
        Self {
            b_enabled: false,
            cutoff: 20.0,
            gain_db: 0.0,
        }
    }
}

/// Settings for the submix dynamics processor preset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSubmixEffectDynamicsProcessorSettings {
    pub dynamics_processor_type: ESubmixEffectDynamicsProcessorType,
    pub peak_mode: ESubmixEffectDynamicsPeakMode,
    pub link_mode: ESubmixEffectDynamicsChannelLinkMode,
    pub input_gain_db: f32,
    pub threshold_db: f32,
    pub ratio: f32,
    pub knee_bandwidth_db: f32,
    pub look_ahead_msec: f32,
    pub attack_time_msec: f32,
    pub release_time_msec: f32,
    pub key_source: ESubmixEffectDynamicsKeySource,
    pub b_channel_linked_deprecated: bool,
    pub b_analog_mode: bool,
    pub b_bypass: bool,
    pub b_key_audition: bool,
    pub key_gain_db: f32,
    pub output_gain_db: f32,
    pub key_highshelf: FSubmixEffectDynamicProcessorFilterSettings,
    pub key_lowshelf: FSubmixEffectDynamicProcessorFilterSettings,
}

impl Default for FSubmixEffectDynamicsProcessorSettings {
    /// Initialize the preset with the engine defaults.
    fn default() -> Self {
        Self {
            dynamics_processor_type: ESubmixEffectDynamicsProcessorType::Compressor,
            peak_mode: ESubmixEffectDynamicsPeakMode::Peak,
            link_mode: ESubmixEffectDynamicsChannelLinkMode::Average,
            input_gain_db: 0.0,
            threshold_db: -6.0,
            ratio: 1.5,
            knee_bandwidth_db: 10.0,
            look_ahead_msec: 3.0,
            attack_time_msec: 10.0,
            release_time_msec: 100.0,
            key_source: ESubmixEffectDynamicsKeySource::Default,
            b_channel_linked_deprecated: true,
            b_analog_mode: true,
            b_bypass: false,
            b_key_audition: false,
            key_gain_db: 0.0,
            output_gain_db: 0.0,
            key_highshelf: FSubmixEffectDynamicProcessorFilterSettings::default(),
            key_lowshelf: FSubmixEffectDynamicProcessorFilterSettings {
                cutoff: 20000.0,
                ..FSubmixEffectDynamicProcessorFilterSettings::default()
            },
        }
    }
}

/// Submix dynamics processor with an optional explicit sidechain key buffer.
pub struct FSubmixEffectDynamicsProcessor {
    dynamics_processor: FDynamicsProcessor,
    b_bypass: bool,
    key_source: ESubmixEffectDynamicsKeySource,
    external_key: Option<Vec<f32>>,
    external_key_num_channels: usize,
    key_scratch: Vec<f32>,
}

impl Default for FSubmixEffectDynamicsProcessor {
    /// Create an uninitialized dynamics processor.
    fn default() -> Self {
        Self {
            dynamics_processor: FDynamicsProcessor::new(),
            b_bypass: false,
            key_source: ESubmixEffectDynamicsKeySource::Default,
            external_key: None,
            external_key_num_channels: 0,
            key_scratch: Vec::new(),
        }
    }
}

impl FSubmixEffectDynamicsProcessor {
    /// Create an uninitialized dynamics processor.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the dynamics processor with eight scratch channels.
    pub fn init(&mut self, sample_rate: f32) {
        self.dynamics_processor.init(sample_rate, 8);
    }

    /// Apply a preset's dynamics settings to the processor.
    pub fn set_settings(&mut self, settings: &FSubmixEffectDynamicsProcessorSettings) {
        self.b_bypass = settings.b_bypass;
        self.key_source = settings.key_source;
        if self.key_source == ESubmixEffectDynamicsKeySource::Default {
            self.external_key = None;
            self.external_key_num_channels = 0;
        }
        match settings.dynamics_processor_type {
            ESubmixEffectDynamicsProcessorType::Compressor => self
                .dynamics_processor
                .set_processing_mode(EDynamicsProcessingMode::Compressor),
            ESubmixEffectDynamicsProcessorType::Limiter => self
                .dynamics_processor
                .set_processing_mode(EDynamicsProcessingMode::Limiter),
            ESubmixEffectDynamicsProcessorType::Expander => self
                .dynamics_processor
                .set_processing_mode(EDynamicsProcessingMode::Expander),
            ESubmixEffectDynamicsProcessorType::Gate => self
                .dynamics_processor
                .set_processing_mode(EDynamicsProcessingMode::Gate),
            ESubmixEffectDynamicsProcessorType::UpwardsCompressor => self
                .dynamics_processor
                .set_processing_mode(EDynamicsProcessingMode::UpwardsCompressor),
            ESubmixEffectDynamicsProcessorType::Count => self
                .dynamics_processor
                .set_processing_mode(EDynamicsProcessingMode::Compressor),
        }
        match settings.peak_mode {
            ESubmixEffectDynamicsPeakMode::MeanSquared => self
                .dynamics_processor
                .set_peak_mode(EPeakMode::MeanSquared),
            ESubmixEffectDynamicsPeakMode::RootMeanSquared => self
                .dynamics_processor
                .set_peak_mode(EPeakMode::RootMeanSquared),
            ESubmixEffectDynamicsPeakMode::Peak => {
                self.dynamics_processor.set_peak_mode(EPeakMode::Peak)
            }
            ESubmixEffectDynamicsPeakMode::Count => {
                self.dynamics_processor.set_peak_mode(EPeakMode::Peak)
            }
        }
        self.dynamics_processor
            .set_lookahead_msec(settings.look_ahead_msec);
        self.dynamics_processor
            .set_attack_time(settings.attack_time_msec);
        self.dynamics_processor
            .set_release_time(settings.release_time_msec);
        self.dynamics_processor.set_threshold(settings.threshold_db);
        self.dynamics_processor.set_ratio(settings.ratio);
        self.dynamics_processor
            .set_knee_bandwidth(settings.knee_bandwidth_db);
        self.dynamics_processor
            .set_input_gain(settings.input_gain_db);
        self.dynamics_processor
            .set_output_gain(settings.output_gain_db);
        self.dynamics_processor
            .set_analog_mode(settings.b_analog_mode);
        self.dynamics_processor
            .set_key_audition(settings.b_key_audition);
        self.dynamics_processor.set_key_gain(settings.key_gain_db);
        self.dynamics_processor
            .set_key_highshelf_cutoff_frequency(settings.key_highshelf.cutoff);
        self.dynamics_processor
            .set_key_highshelf_enabled(settings.key_highshelf.b_enabled);
        self.dynamics_processor
            .set_key_highshelf_gain(settings.key_highshelf.gain_db);
        self.dynamics_processor
            .set_key_lowshelf_cutoff_frequency(settings.key_lowshelf.cutoff);
        self.dynamics_processor
            .set_key_lowshelf_enabled(settings.key_lowshelf.b_enabled);
        self.dynamics_processor
            .set_key_lowshelf_gain(settings.key_lowshelf.gain_db);
        let link_mode = match settings.link_mode {
            ESubmixEffectDynamicsChannelLinkMode::Disabled => {
                EDynamicsProcessorChannelLinkMode::Disabled
            }
            ESubmixEffectDynamicsChannelLinkMode::Average => {
                EDynamicsProcessorChannelLinkMode::Average
            }
            ESubmixEffectDynamicsChannelLinkMode::Peak => EDynamicsProcessorChannelLinkMode::Peak,
            ESubmixEffectDynamicsChannelLinkMode::Count => {
                EDynamicsProcessorChannelLinkMode::Average
            }
        };
        self.dynamics_processor.set_channel_link_mode(link_mode);
    }

    /// Provide or clear the explicit sidechain key buffer.
    pub fn set_external_key(&mut self, key: Option<Vec<f32>>, num_channels: usize) {
        self.external_key = key;
        self.external_key_num_channels = num_channels;
    }
}

impl FSoundEffectSubmix for FSubmixEffectDynamicsProcessor {
    /// Process one interleaved audio block through the dynamics processor.
    fn on_process_audio(
        &mut self,
        in_data: &FSoundEffectSubmixInputData,
        out_data: &mut FSoundEffectSubmixOutputData,
    ) {
        if self.b_bypass {
            let count = in_data.audio_buffer.len().min(out_data.audio_buffer.len());
            out_data.audio_buffer[..count].copy_from_slice(&in_data.audio_buffer[..count]);
            return;
        }
        if in_data.num_channels == 0 || in_data.num_channels != out_data.num_channels {
            let count = in_data.audio_buffer.len().min(out_data.audio_buffer.len());
            out_data.audio_buffer[..count].copy_from_slice(&in_data.audio_buffer[..count]);
            return;
        }
        if in_data.num_channels != self.dynamics_processor.get_num_channels() {
            self.dynamics_processor
                .set_num_channels(in_data.num_channels);
        }
        let external_key_valid = self.key_source != ESubmixEffectDynamicsKeySource::Default
            && self.external_key.is_some()
            && self.external_key_num_channels > 0;
        if self.key_source == ESubmixEffectDynamicsKeySource::Default {
            if in_data.num_channels != self.dynamics_processor.get_key_num_channels() {
                self.dynamics_processor
                    .set_key_num_channels(in_data.num_channels);
            }
            self.dynamics_processor.process_audio(
                &in_data.audio_buffer,
                &mut out_data.audio_buffer,
                None,
                None,
            );
        } else if external_key_valid {
            if self.external_key_num_channels != self.dynamics_processor.get_key_num_channels() {
                self.dynamics_processor
                    .set_key_num_channels(self.external_key_num_channels);
            }
            let key = self.external_key.as_deref().unwrap_or(&[]);
            self.dynamics_processor.process_audio(
                &in_data.audio_buffer,
                &mut out_data.audio_buffer,
                Some(key),
                None,
            );
        } else {
            let expected_key_samples = in_data.num_channels * in_data.num_frames;
            self.key_scratch.clear();
            self.key_scratch.resize(expected_key_samples, 0.0);
            if in_data.num_channels != self.dynamics_processor.get_key_num_channels() {
                self.dynamics_processor
                    .set_key_num_channels(in_data.num_channels);
            }
            self.dynamics_processor.process_audio(
                &in_data.audio_buffer,
                &mut out_data.audio_buffer,
                Some(&self.key_scratch),
                None,
            );
        }
    }
}

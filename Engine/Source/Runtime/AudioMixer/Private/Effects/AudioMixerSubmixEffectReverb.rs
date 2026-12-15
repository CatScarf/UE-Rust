use crate::submix::{
    FAudioEffectParameters, FAudioReverbEffect, FSoundEffectSubmix, FSoundEffectSubmixInputData,
    FSoundEffectSubmixOutputData,
};
use signal_processing::dsp::convert_to_decibels;
use signal_processing::early_reflections_fast::FEarlyReflectionsFastSettings;
use signal_processing::late_reflections_fast::FLateReflectionsFastSettings;
use signal_processing::reverb_fast::{EQuadBehavior, FPlateReverbFast, FPlateReverbFastSettings};

const MIN_WETNESS: f32 = 0.0;
const MAX_WETNESS: f32 = 10.0;

const DECAY_KEYS: [(f32, f32); 7] = [
    (0.0, 0.99),
    (2.0, 0.45),
    (5.0, 0.15),
    (10.0, 0.1),
    (18.0, 0.01),
    (19.0, 0.002),
    (20.0, 0.0001),
];

/// Editable settings for the submix reverb preset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSubmixEffectReverbSettings {
    pub b_bypass_early_reflections: bool,
    pub reflections_delay: f32,
    pub gain_hf: f32,
    pub reflections_gain: f32,
    pub b_bypass_late_reflections: bool,
    pub late_delay: f32,
    pub decay_time: f32,
    pub density: f32,
    pub diffusion: f32,
    pub air_absorption_gain_hf: f32,
    pub decay_hf_ratio: f32,
    pub late_gain: f32,
    pub gain: f32,
    pub wet_level: f32,
    pub dry_level: f32,
    pub b_bypass: bool,
}

impl Default for FSubmixEffectReverbSettings {
    /// Initialize the reverb effect settings with the preset defaults.
    fn default() -> Self {
        Self {
            b_bypass_early_reflections: false,
            reflections_delay: 0.007,
            gain_hf: 0.89,
            reflections_gain: 0.05,
            b_bypass_late_reflections: false,
            late_delay: 0.1,
            decay_time: 1.49,
            density: 0.85,
            diffusion: 0.85,
            air_absorption_gain_hf: 0.994,
            decay_hf_ratio: 0.83,
            late_gain: 1.26,
            gain: 0.0,
            wet_level: 0.3,
            dry_level: 0.0,
            b_bypass: false,
        }
    }
}

/// Runtime submix effect wrapping the fast plate reverb.
pub struct FSubmixEffectReverb {
    settings: FSubmixEffectReverbSettings,
    sample_rate: f32,
    plate_reverb: Option<FPlateReverbFast>,
    wet_dry: [f32; 2],
    last_wet_dry: [f32; 2],
}

impl Default for FSubmixEffectReverb {
    /// Create an uninitialized reverb effect.
    fn default() -> Self {
        Self {
            settings: FSubmixEffectReverbSettings::default(),
            sample_rate: 1.0,
            plate_reverb: None,
            wet_dry: [-1.0, -1.0],
            last_wet_dry: [-1.0, -1.0],
        }
    }
}

impl FSubmixEffectReverb {
    /// Create an uninitialized reverb effect.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the plate reverb at the mixer sample rate.
    pub fn init(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        let early = FEarlyReflectionsFastSettings {
            decay: 0.9,
            absorption: 0.7,
            gain: 1.0,
            pre_delay_msec: 0.0,
            bandwidth: 0.8,
        };
        let late = FLateReflectionsFastSettings {
            late_delay_msec: 0.0,
            late_gain_db: 0.0,
            bandwidth: 0.54,
            diffusion: 0.6,
            dampening: 0.35,
            decay: 0.15,
            density: 0.85,
        };
        let settings = FPlateReverbFastSettings {
            early_reflections: early,
            late_reflections: late,
            b_enable_early_reflections: true,
            b_enable_late_reflections: true,
            quad_behavior: EQuadBehavior::StereoOnly,
        };
        self.plate_reverb = Some(FPlateReverbFast::new(sample_rate, 512, &settings));
    }

    /// Copy the current preset settings into the runtime effect.
    pub fn on_preset_changed(&mut self) {
        let settings = self.settings;
        let reverb_effect = FAudioReverbEffect {
            time: 0.0,
            volume: if settings.b_bypass {
                0.0
            } else {
                settings.wet_level.clamp(MIN_WETNESS, MAX_WETNESS)
            },
            density: settings.density,
            diffusion: settings.diffusion,
            gain: settings.gain,
            gain_hf: settings.gain_hf,
            decay_time: settings.decay_time,
            decay_hf_ratio: settings.decay_hf_ratio,
            reflections_gain: settings.reflections_gain,
            reflections_delay: settings.reflections_delay,
            late_gain: settings.late_gain,
            late_delay: settings.late_delay,
            air_absorption_gain_hf: settings.air_absorption_gain_hf,
            room_rolloff_factor: 0.0,
            bypass_early_reflections: settings.b_bypass_early_reflections,
            bypass_late_reflections: settings.b_bypass_late_reflections,
        };
        self.set_parameters(&FAudioEffectParameters::Reverb(reverb_effect));
        self.wet_dry = [
            if settings.b_bypass {
                0.0
            } else {
                settings.wet_level.clamp(MIN_WETNESS, MAX_WETNESS)
            },
            if settings.b_bypass {
                1.0
            } else {
                settings.dry_level
            },
        ];
    }

    /// Replace the preset and update the runtime parameters.
    pub fn set_settings(&mut self, settings: FSubmixEffectReverbSettings) {
        self.settings = settings;
        self.on_preset_changed();
    }

    /// Return the current preset settings.
    pub fn get_settings(&self) -> FSubmixEffectReverbSettings {
        self.settings
    }

    /// Apply default reverb parameters to the fast plate reverb.
    pub fn set_reverb_parameters(&mut self, params: &FAudioReverbEffect) {
        let mut settings = FPlateReverbFastSettings {
            b_enable_early_reflections: !params.bypass_early_reflections,
            b_enable_late_reflections: !params.bypass_late_reflections,
            ..FPlateReverbFastSettings::default()
        };
        settings.early_reflections.gain = map_clamped(params.reflections_gain, 0.0, 3.16, 0.0, 1.0);
        settings.early_reflections.pre_delay_msec =
            map_clamped(params.reflections_delay, 0.0, 0.3, 0.0, 300.0);
        settings.early_reflections.bandwidth =
            map_clamped(1.0 - params.gain_hf, 0.0, 1.0, 0.0, 1.0);
        settings.late_reflections.late_delay_msec =
            map_clamped(params.late_delay, 0.0, 0.1, 0.0, 100.0);
        let late_gain_linear = map_clamped(params.gain, 0.0, 1.0, 0.0, 1.0);
        settings.late_reflections.late_gain_db = convert_to_decibels(late_gain_linear);
        settings.late_reflections.bandwidth =
            map_clamped(params.air_absorption_gain_hf, 0.0, 1.0, 0.1, 0.6);
        settings.late_reflections.diffusion = map_clamped(params.diffusion, 0.05, 1.0, 0.0, 0.95);
        settings.late_reflections.dampening =
            map_clamped(params.decay_hf_ratio, 0.05, 1.95, 0.0, 0.999);
        settings.late_reflections.density = map_clamped(params.density, 0.0, 0.95, 0.06, 1.0);
        settings.late_reflections.decay = eval_decay_curve(params.decay_time);
        if let Some(reverb) = self.plate_reverb.as_mut() {
            reverb.set_settings(&settings);
        }
    }

    /// Return the dry output level for submix mixing.
    pub fn get_dry_level(&self) -> f32 {
        self.wet_dry[1]
    }

    /// Update the fast plate reverb quad behavior selection.
    pub fn update_quad_behavior(&mut self, quad_behavior: EQuadBehavior) {
        let Some(reverb) = self.plate_reverb.as_mut() else {
            return;
        };
        if reverb.get_settings().quad_behavior != quad_behavior {
            let mut settings = *reverb.get_settings();
            settings.quad_behavior = quad_behavior;
            reverb.set_settings(&settings);
        }
    }
}

impl FSoundEffectSubmix for FSubmixEffectReverb {
    /// Update the effect from default reverb parameters.
    fn set_parameters(&mut self, parameters: &FAudioEffectParameters) -> bool {
        let FAudioEffectParameters::Reverb(reverb) = parameters else {
            return false;
        };
        self.set_reverb_parameters(reverb);
        self.wet_dry = [reverb.volume, 0.0];
        true
    }

    /// Accept default reverb parameters.
    fn supports_default_reverb(&self) -> bool {
        true
    }

    /// Force downmixed submix audio to stereo input.
    fn get_desired_input_channel_count_override(&self) -> Option<usize> {
        Some(2)
    }

    /// Return the most recent dry level.
    fn get_dry_level(&self) -> f32 {
        self.wet_dry[1]
    }

    /// Process one stereo input block through the reverb effect.
    fn on_process_audio(
        &mut self,
        in_data: &FSoundEffectSubmixInputData,
        out_data: &mut FSoundEffectSubmixOutputData,
    ) {
        if in_data.num_channels != 2 || out_data.num_channels < 2 {
            return;
        }
        if self.plate_reverb.is_none() {
            self.init(self.sample_rate);
        }
        let mut last_wet = self.last_wet_dry[0];
        if last_wet < 0.0 {
            last_wet = self.wet_dry[0];
        }
        let frames = in_data.audio_buffer.len() / in_data.num_channels.max(1);
        if frames == 0 {
            return;
        }
        let mut wet_input = vec![0.0; in_data.audio_buffer.len()];
        for frame in 0..frames {
            let alpha = if frames > 1 {
                frame as f32 / (frames - 1) as f32
            } else {
                1.0
            };
            let wet = last_wet + (self.wet_dry[0] - last_wet) * alpha;
            for channel in 0..in_data.num_channels {
                let index = frame * in_data.num_channels + channel;
                wet_input[index] = in_data.audio_buffer[index] * wet;
            }
        }
        if let Some(reverb) = self.plate_reverb.as_mut() {
            reverb.process_audio(
                &wet_input,
                in_data.num_channels,
                &mut out_data.audio_buffer,
                out_data.num_channels,
            );
        }
        self.last_wet_dry = self.wet_dry;
    }
}

/// Map a value through a clamped linear input and output range.
fn map_clamped(value: f32, in_min: f32, in_max: f32, out_min: f32, out_max: f32) -> f32 {
    let normalized = ((value - in_min) / (in_max - in_min)).clamp(0.0, 1.0);
    out_min + (out_max - out_min) * normalized
}

/// Evaluate the decay-time mapping curve with piecewise linear segments.
fn eval_decay_curve(time: f32) -> f32 {
    if time <= DECAY_KEYS[0].0 {
        return DECAY_KEYS[0].1;
    }
    if time >= DECAY_KEYS[DECAY_KEYS.len() - 1].0 {
        return DECAY_KEYS[DECAY_KEYS.len() - 1].1;
    }
    for keys in DECAY_KEYS.windows(2) {
        let (x0, y0) = keys[0];
        let (x1, y1) = keys[1];
        if time <= x1 {
            let alpha = (time - x0) / (x1 - x0);
            return y0 + (y1 - y0) * alpha;
        }
    }
    DECAY_KEYS[0].1
}

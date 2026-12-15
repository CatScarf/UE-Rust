use crate::buffer_one_pole_lpf::FBufferOnePoleLPF;
use crate::dsp;
use crate::feedback_delay_network::{FFDNCoefficients, FFDNDelaySettings, FFeedbackDelayNetwork};
use crate::float_array_math;
use crate::integer_delay::FIntegerDelay;

/// Settings for the fast early-reflections reverb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FEarlyReflectionsFastSettings {
    pub gain: f32,
    pub pre_delay_msec: f32,
    pub bandwidth: f32,
    pub decay: f32,
    pub absorption: f32,
}

impl Default for FEarlyReflectionsFastSettings {
    /// Create the UE default early-reflections settings.
    fn default() -> Self {
        Self {
            gain: 1.0,
            pre_delay_msec: 0.0,
            bandwidth: 0.8,
            decay: 0.5,
            absorption: 0.7,
        }
    }
}

/// Converts a linear bandwidth value to the logarithmic filter scale.
fn normalized_linear_to_log(linear: f32) -> f32 {
    (1.0 + linear).ln() * (1.0 / 2.0f32.ln())
}

/// Early reflections using a predelay, low-pass and four-channel FDN.
pub struct FEarlyReflectionsFast {
    settings: FEarlyReflectionsFastSettings,
    sample_rate: f32,
    left_coefficients: FFDNCoefficients,
    right_coefficients: FFDNCoefficients,
    left_fdn: FFeedbackDelayNetwork,
    right_fdn: FFeedbackDelayNetwork,
    left_pre_delay: FIntegerDelay,
    right_pre_delay: FIntegerDelay,
    left_input_lpf: FBufferOnePoleLPF,
    right_input_lpf: FBufferOnePoleLPF,
}

impl FEarlyReflectionsFast {
    /// Minimum early-reflections gain.
    pub const MIN_GAIN: f32 = 0.0;
    /// Maximum early-reflections gain.
    pub const MAX_GAIN: f32 = 0.9999;
    /// Maximum predelay in milliseconds.
    pub const MAX_PRE_DELAY: f32 = 1000.0;
    /// Minimum predelay in milliseconds.
    pub const MIN_PRE_DELAY: f32 = 0.0;
    /// Maximum bandwidth value.
    pub const MAX_BANDWIDTH: f32 = 0.99999;
    /// Minimum bandwidth value.
    pub const MIN_BANDWIDTH: f32 = 0.0;
    /// Maximum decay value.
    pub const MAX_DECAY: f32 = 1.0;
    /// Minimum decay value.
    pub const MIN_DECAY: f32 = 0.0001;
    /// Maximum absorption value.
    pub const MAX_ABSORPTION: f32 = 0.99999;
    /// Minimum absorption value.
    pub const MIN_ABSORPTION: f32 = 0.0;

    /// Create the fast early-reflections processor for a sample rate.
    pub fn new(
        sample_rate: f32,
        max_num_internal_buffer_samples: i32,
        settings: &FEarlyReflectionsFastSettings,
    ) -> Self {
        let left_fdn = FFeedbackDelayNetwork::new(
            max_num_internal_buffer_samples,
            FFDNDelaySettings::default_left_delays(sample_rate),
        );
        let right_fdn = FFeedbackDelayNetwork::new(
            max_num_internal_buffer_samples,
            FFDNDelaySettings::default_right_delays(sample_rate),
        );
        let max_predelay_samples = (sample_rate as i32) * 2;
        let left_pre_delay = FIntegerDelay::new(
            max_predelay_samples as usize,
            0,
            max_num_internal_buffer_samples.max(0) as usize,
        );
        let right_pre_delay = FIntegerDelay::new(
            max_predelay_samples as usize,
            0,
            max_num_internal_buffer_samples.max(0) as usize,
        );
        let mut processor = Self {
            settings: *settings,
            sample_rate,
            left_coefficients: FFDNCoefficients {
                input_scale: 0.25,
                ..FFDNCoefficients::default()
            },
            right_coefficients: FFDNCoefficients {
                input_scale: 0.25,
                ..FFDNCoefficients::default()
            },
            left_fdn,
            right_fdn,
            left_pre_delay,
            right_pre_delay,
            left_input_lpf: FBufferOnePoleLPF::new(0.0),
            right_input_lpf: FBufferOnePoleLPF::new(0.0),
        };
        Self::clamp_settings(&mut processor.settings);
        processor.apply_settings();
        processor
    }

    /// Clamp settings into their supported ranges.
    pub fn clamp_settings(settings: &mut FEarlyReflectionsFastSettings) {
        settings.gain = dsp::clamp(settings.gain, Self::MIN_GAIN, Self::MAX_GAIN);
        settings.pre_delay_msec = dsp::clamp(
            settings.pre_delay_msec,
            Self::MIN_PRE_DELAY,
            Self::MAX_PRE_DELAY,
        );
        settings.bandwidth =
            dsp::clamp(settings.bandwidth, Self::MIN_BANDWIDTH, Self::MAX_BANDWIDTH);
        settings.decay = dsp::clamp(settings.decay, Self::MIN_DECAY, Self::MAX_DECAY);
        settings.absorption = dsp::clamp(
            settings.absorption,
            Self::MIN_ABSORPTION,
            Self::MAX_ABSORPTION,
        );
    }

    /// Copy, clamp and apply new settings.
    pub fn set_settings(&mut self, settings: &FEarlyReflectionsFastSettings) {
        self.settings = *settings;
        Self::clamp_settings(&mut self.settings);
        self.apply_settings();
    }

    /// Apply the current settings to the predelay, filters and FDN coefficients.
    fn apply_settings(&mut self) {
        let delay_samples =
            ((self.sample_rate as i32) as f32 * self.settings.pre_delay_msec / 1000.0) as i32;
        self.left_pre_delay
            .set_delay_length_samples(delay_samples.max(0) as usize);
        self.right_pre_delay
            .set_delay_length_samples(delay_samples.max(0) as usize);
        let lpf_g = normalized_linear_to_log(self.settings.bandwidth);
        self.left_input_lpf.set_g(lpf_g);
        self.right_input_lpf.set_g(lpf_g);
        let absorption = self.settings.absorption;
        self.left_coefficients.lpfb[0] = (absorption + 0.1).min(0.9999);
        self.left_coefficients.lpfb[1] = (absorption - 0.12).min(0.9999);
        self.left_coefficients.lpfb[2] = (absorption + 0.08).min(0.9999);
        self.left_coefficients.lpfb[3] = (absorption - 0.07).min(0.9999);
        self.left_coefficients.lpfa =
            std::array::from_fn(|index| 1.0 - self.left_coefficients.lpfb[index]);
        self.left_coefficients.apfg = [0.1, 0.2, 0.3, 0.4];
        self.right_coefficients.lpfb[0] = (absorption + 0.17).min(0.999);
        self.right_coefficients.lpfb[1] = (absorption - 0.07).min(0.999);
        self.right_coefficients.lpfb[2] = (absorption + 0.05).min(0.999);
        self.right_coefficients.lpfb[3] = (absorption - 0.11).min(0.999);
        self.right_coefficients.lpfa =
            std::array::from_fn(|index| 1.0 - self.right_coefficients.lpfb[index]);
        self.right_coefficients.apfg = [0.1, 0.2, 0.3, 0.4];
        let feedback = (1.0 - self.settings.decay) * 0.5;
        self.left_coefficients.feedback = feedback;
        self.right_coefficients.feedback = feedback;
        self.left_fdn.set_coefficients(self.left_coefficients);
        self.right_fdn.set_coefficients(self.right_coefficients);
    }

    /// Process interleaved input into separate left and right output buffers.
    pub fn process_audio(
        &mut self,
        in_samples: &[f32],
        num_channels: usize,
        out_left_samples: &mut [f32],
        out_right_samples: &mut [f32],
    ) {
        assert!(
            num_channels == 1 || num_channels == 2,
            "Early reflections only support one or two channel input"
        );
        let num_frames = in_samples.len() / num_channels;
        assert!(
            out_left_samples.len() >= num_frames && out_right_samples.len() >= num_frames,
            "Early reflection output buffers are too short"
        );
        let mut left_input = vec![0.0f32; num_frames];
        let mut right_input = vec![0.0f32; num_frames];
        if num_channels == 1 {
            left_input.copy_from_slice(&in_samples[..num_frames]);
            right_input.copy_from_slice(&in_samples[..num_frames]);
        } else {
            for frame in 0..num_frames {
                left_input[frame] = in_samples[frame * 2];
                right_input[frame] = in_samples[frame * 2 + 1];
            }
        }
        let mut left_pre = vec![0.0f32; num_frames];
        let mut right_pre = vec![0.0f32; num_frames];
        self.left_pre_delay
            .process_audio(&left_input, &mut left_pre);
        self.right_pre_delay
            .process_audio(&right_input, &mut right_pre);
        let mut left_lpf = vec![0.0f32; num_frames];
        let mut right_lpf = vec![0.0f32; num_frames];
        self.left_input_lpf.process_audio(&left_pre, &mut left_lpf);
        self.right_input_lpf
            .process_audio(&right_pre, &mut right_lpf);
        self.left_fdn.process_audio(&left_lpf, out_left_samples);
        self.right_fdn.process_audio(&right_lpf, out_right_samples);
        float_array_math::array_multiply_by_constant_in_place(
            &mut out_left_samples[..num_frames],
            self.settings.gain,
        );
        float_array_math::array_multiply_by_constant_in_place(
            &mut out_right_samples[..num_frames],
            self.settings.gain,
        );
    }

    /// Clear predelay, filter and FDN audio history.
    pub fn flush_audio(&mut self) {
        self.left_pre_delay.reset();
        self.right_pre_delay.reset();
        self.left_input_lpf.flush_audio();
        self.right_input_lpf.flush_audio();
        self.left_fdn.flush_audio();
        self.right_fdn.flush_audio();
    }
}

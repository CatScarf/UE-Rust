use crate::dsp;
use std::f32::consts::FRAC_PI_2;

/// Wave shaper transfer-function type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EWaveShaperType {
    Sin,
    #[default]
    ATan,
    Tanh,
    Cubic,
    HardClip,
}

/// Digital wave-shaping distortion effect.
#[derive(Clone, Debug)]
pub struct FWaveShaper {
    amount: f32,
    output_gain: f32,
    bias: f32,
    shape_type: EWaveShaperType,
    one_over_atan_amount: f32,
    one_over_tanh_amount: f32,
}

impl Default for FWaveShaper {
    /// Create a unity ATan wave shaper.
    fn default() -> Self {
        let amount = 1.0f32;
        Self {
            amount,
            output_gain: 1.0,
            bias: 0.0,
            shape_type: EWaveShaperType::ATan,
            one_over_atan_amount: 1.0 / amount.atan(),
            one_over_tanh_amount: 1.0 / dsp::fast_tanh(amount),
        }
    }
}

impl FWaveShaper {
    /// Create a unity ATan wave shaper.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the sample-rate-independent shaper.
    pub fn init(&mut self, _sample_rate: f32) {}

    /// Set the shaping amount, clamped to at least one.
    pub fn set_amount(&mut self, amount: f32) {
        self.amount = amount.max(1.0);
        self.one_over_atan_amount = 1.0 / self.amount.atan();
        self.one_over_tanh_amount = 1.0 / dsp::fast_tanh(self.amount);
    }

    /// Set the input DC bias.
    pub fn set_bias(&mut self, bias: f32) {
        self.bias = bias.clamp(-1.0, 1.0);
    }

    /// Set the output gain in decibels.
    pub fn set_output_gain_db(&mut self, gain_db: f32) {
        self.output_gain = dsp::convert_to_linear(gain_db);
    }

    /// Set the linear output gain.
    pub fn set_output_gain_linear(&mut self, gain_linear: f32) {
        self.output_gain = gain_linear;
    }

    /// Select the transfer function.
    pub fn set_type(&mut self, shape_type: EWaveShaperType) {
        self.shape_type = shape_type;
    }

    /// Process one sample with the legacy ATan transfer function.
    pub fn process_audio(&self, in_sample: f32) -> f32 {
        self.process_atan_value(in_sample)
    }

    /// Process a buffer with the configured transfer function.
    pub fn process_audio_buffer(&self, in_buffer: &[f32], out_buffer: &mut [f32]) {
        match self.shape_type {
            EWaveShaperType::ATan => {
                for (input, output) in in_buffer.iter().zip(out_buffer.iter_mut()) {
                    *output = self.process_atan_value(*input);
                }
            }
            EWaveShaperType::Cubic => {
                for (input, output) in in_buffer.iter().zip(out_buffer.iter_mut()) {
                    *output = self.process_cubic_value(*input);
                }
            }
            EWaveShaperType::Sin => {
                for (input, output) in in_buffer.iter().zip(out_buffer.iter_mut()) {
                    *output = self.process_sin_value(*input);
                }
            }
            EWaveShaperType::HardClip => {
                for (input, output) in in_buffer.iter().zip(out_buffer.iter_mut()) {
                    *output = self.process_hard_clip_value(*input);
                }
            }
            EWaveShaperType::Tanh => {
                for (input, output) in in_buffer.iter().zip(out_buffer.iter_mut()) {
                    *output = self.process_tanh_value(*input);
                }
            }
        }
    }

    /// Evaluate the ATan transfer function.
    fn process_atan_value(&self, input: f32) -> f32 {
        self.output_gain * ((input + self.bias) * self.amount).atan() * self.one_over_atan_amount
    }

    /// Evaluate the tanh transfer function.
    fn process_tanh_value(&self, input: f32) -> f32 {
        self.output_gain
            * dsp::fast_tanh((input + self.bias) * self.amount)
            * self.one_over_tanh_amount
    }

    /// Evaluate the cubic transfer function.
    fn process_cubic_value(&self, input: f32) -> f32 {
        const CUBIC_MAX: f32 = 2.0 / 3.0;
        let sample = (input + self.bias) * self.amount;
        let shaped = if sample.abs() > 1.0 {
            sample.signum() * CUBIC_MAX
        } else {
            sample - sample * sample * sample / 3.0
        };
        shaped * self.output_gain
    }

    /// Evaluate the sine transfer function.
    fn process_sin_value(&self, input: f32) -> f32 {
        let sample = (input + self.bias) * self.amount;
        let shaped = if sample.abs() > FRAC_PI_2 {
            sample.signum()
        } else {
            dsp::fast_sin3(sample)
        };
        shaped * self.output_gain
    }

    /// Evaluate the hard-clip transfer function.
    fn process_hard_clip_value(&self, input: f32) -> f32 {
        self.output_gain * (self.amount * (input + self.bias)).clamp(-1.0, 1.0)
    }
}

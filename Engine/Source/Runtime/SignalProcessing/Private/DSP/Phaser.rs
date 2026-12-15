use crate::dsp;
use crate::filter::{EBiquadFilter, FBiquadFilter};
use crate::lfo::{ELFO, FLFO};

const SMALL_NUMBER: f32 = 1.0e-8;

/// Phaser effect with six cascaded all-pass stages per stereo channel.
pub struct FPhaser {
    control_sample_count: i32,
    control_rate: i32,
    frequency: f32,
    wet_level: f32,
    feedback: f32,
    lfo_type: ELFO,
    apfs: Vec<Vec<FBiquadFilter>>,
    apf_frequency_ranges: [[f32; 2]; 6],
    feedback_frame: [f32; 2],
    lfo: FLFO,
    num_channels: usize,
    b_is_biquad_phase: bool,
}

impl Default for FPhaser {
    /// Create a phaser with the engine's default stereo settings.
    fn default() -> Self {
        Self {
            control_sample_count: 0,
            control_rate: 256,
            frequency: 0.2,
            wet_level: 0.4,
            feedback: 0.2,
            lfo_type: ELFO::Sine,
            apfs: Vec::new(),
            apf_frequency_ranges: [[0.0; 2]; 6],
            feedback_frame: [0.0; 2],
            lfo: FLFO::new(),
            num_channels: 0,
            b_is_biquad_phase: true,
        }
    }
}

impl FPhaser {
    /// Create a phaser with default settings.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the all-pass stages and control-rate LFO.
    pub fn init(&mut self, sample_rate: f32, in_num_channels: i32) {
        self.num_channels = in_num_channels.clamp(0, 2) as usize;
        self.apfs.clear();
        for _ in 0..self.num_channels {
            let mut stages = Vec::with_capacity(6);
            for _ in 0..6 {
                let mut filter = FBiquadFilter::new();
                filter.init(sample_rate, 1, EBiquadFilter::AllPass, 1000.0, 1.0, 0.0);
                stages.push(filter);
            }
            self.apfs.push(stages);
        }
        let control_sample_rate = sample_rate / self.control_rate as f32;
        let _ = self.lfo.init(control_sample_rate, 0, None, 0);
        self.lfo.set_frequency(self.frequency);
        self.lfo.set_type(self.lfo_type);
        self.lfo.update();
        self.lfo.start();
        let sample_rate_ratio = sample_rate / 48000.0;
        self.apf_frequency_ranges = [
            [16.0 * sample_rate_ratio, 1600.0 * sample_rate_ratio],
            [33.0 * sample_rate_ratio, 3300.0 * sample_rate_ratio],
            [48.0 * sample_rate_ratio, 4800.0 * sample_rate_ratio],
            [98.0 * sample_rate_ratio, 9800.0 * sample_rate_ratio],
            [160.0 * sample_rate_ratio, 16000.0 * sample_rate_ratio],
            [220.0 * sample_rate_ratio, 22000.0 * sample_rate_ratio],
        ];
        self.feedback_frame = [0.0; 2];
    }

    /// Set the LFO rate in hertz.
    pub fn set_frequency(&mut self, in_freq_hz: f32) {
        if in_freq_hz != self.frequency {
            self.frequency = in_freq_hz.max(SMALL_NUMBER);
            self.lfo.set_frequency(self.frequency);
            self.lfo.update();
        }
    }

    /// Set the wet mix level.
    pub fn set_wet_level(&mut self, in_wet_level: f32) {
        if in_wet_level != self.wet_level {
            self.wet_level = in_wet_level.clamp(0.0, 1.0);
        }
    }

    /// Set the feedback amount.
    pub fn set_feedback(&mut self, in_feedback: f32) {
        if in_feedback != self.feedback {
            self.feedback = in_feedback.clamp(0.0, 1.0);
        }
    }

    /// Set the LFO waveform.
    pub fn set_lfo_type(&mut self, in_lfo_type: ELFO) {
        if in_lfo_type != self.lfo_type {
            self.lfo_type = in_lfo_type;
            self.lfo.set_type(self.lfo_type);
            self.lfo.update();
        }
    }

    /// Enable or disable quadrature LFO phase for the second channel.
    pub fn set_quad_phase(&mut self, in_quad_phase: bool) {
        self.b_is_biquad_phase = in_quad_phase;
    }

    /// Recompute all-pass cutoff frequencies for one channel from the LFO value.
    fn compute_new_coefficients(&mut self, channel_index: usize, lfo_value: f32) {
        let Some(stages) = self.apfs.get_mut(channel_index) else {
            return;
        };
        for (apf_index, stage) in stages.iter_mut().enumerate() {
            let range = self.apf_frequency_ranges[apf_index];
            let new_frequency = range[0] + (range[1] - range[0]) * lfo_value;
            stage.set_frequency(new_frequency);
        }
    }

    /// Process one interleaved stereo frame.
    pub fn process_audio_frame(&mut self, in_frame: &[f32], out_frame: &mut [f32]) {
        self.control_sample_count &= self.control_rate - 1;
        if self.control_sample_count == 0 {
            let mut lfo_quad_output = 0.0f32;
            let mut lfo_output = self.lfo.generate(Some(&mut lfo_quad_output));
            lfo_output = dsp::get_unipolar(lfo_output).clamp(0.0, 1.0);
            self.compute_new_coefficients(0, lfo_output);
            let second_phase = if self.b_is_biquad_phase {
                dsp::get_unipolar(lfo_quad_output)
            } else {
                lfo_output
            };
            self.compute_new_coefficients(1, second_phase);
        }
        self.control_sample_count += 1;
        for channel in 0..self.num_channels {
            let input_sample = in_frame.get(channel).copied().unwrap_or(0.0);
            let feedback_sample = self.feedback_frame[channel];
            let mut in_sample = [input_sample + feedback_sample * self.feedback];
            let mut out_sample = [0.0f32];
            if let Some(stages) = self.apfs.get_mut(channel) {
                for stage in stages.iter_mut() {
                    stage.process_audio_frame(&in_sample, &mut out_sample);
                    in_sample[0] = out_sample[0];
                }
            }
            self.feedback_frame[channel] = out_sample[0];
            if let Some(output) = out_frame.get_mut(channel) {
                *output = self.wet_level * out_sample[0] + (1.0 - self.wet_level) * input_sample;
            }
        }
    }

    /// Process an interleaved audio buffer.
    pub fn process_audio(&mut self, in_buffer: &[f32], out_buffer: &mut [f32]) {
        if self.num_channels == 0 {
            return;
        }
        for sample_index in (0..in_buffer.len()).step_by(self.num_channels) {
            let input_end = (sample_index + self.num_channels).min(in_buffer.len());
            let output_end = (sample_index + self.num_channels).min(out_buffer.len());
            if output_end < input_end {
                break;
            }
            self.process_audio_frame(
                &in_buffer[sample_index..input_end],
                &mut out_buffer[sample_index..output_end],
            );
        }
    }
}

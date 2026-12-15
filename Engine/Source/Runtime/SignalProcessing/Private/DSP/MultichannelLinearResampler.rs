#[path = "AllPassFilter.rs"]
pub mod all_pass_filter;
#[path = "AllPassFractionalDelay.rs"]
pub mod all_pass_fractional_delay;
#[path = "Ambisonics.rs"]
pub mod ambisonics;
#[path = "AudioBufferDistanceAttenuation.rs"]
pub mod audio_buffer_distance_attenuation;
#[path = "AudioFFT.rs"]
pub mod audio_fft;
#[path = "AudioLinearCurve.rs"]
pub mod audio_linear_curve;
#[path = "BiQuadFilter.rs"]
pub mod biquad;
#[path = "BufferOnePoleLPF.rs"]
pub mod buffer_one_pole_lpf;
#[path = "Chorus.rs"]
pub mod chorus;
#[path = "Delay.rs"]
pub mod delay;
#[path = "DelayStereo.rs"]
pub mod delay_stereo;
#[path = "Dsp.rs"]
pub mod dsp;
#[path = "DynamicDelayAPF.rs"]
pub mod dynamic_delay_apf;
#[path = "DynamicsProcessor.rs"]
pub mod dynamics_processor;
#[path = "EarlyReflectionsFast.rs"]
pub mod early_reflections_fast;
#[path = "Envelope.rs"]
pub mod envelope;
#[path = "EnvelopeFollower.rs"]
pub mod envelope_follower;
#[path = "FeedbackDelayNetwork.rs"]
pub mod feedback_delay_network;
#[path = "FFTAlgorithm.rs"]
pub mod fft_algorithm;
#[path = "Filter.rs"]
pub mod filter;
#[path = "Flanger.rs"]
pub mod flanger;
#[path = "FloatArrayMath.rs"]
pub mod float_array_math;
#[path = "IntegerDelay.rs"]
pub mod integer_delay;
#[path = "InterpolatedOnePole.rs"]
pub mod interpolated_one_pole;
#[path = "LateReflectionsFast.rs"]
pub mod late_reflections_fast;
#[path = "LFO.rs"]
pub mod lfo;
#[path = "LinearInterpFractionalDelay.rs"]
pub mod linear_interp_fractional_delay;
#[path = "LongDelayAPF.rs"]
pub mod long_delay_apf;
#[path = "ModulationMatrix.rs"]
pub mod modulation_matrix;
#[path = "Noise.rs"]
pub mod noise;
#[path = "OnePole.rs"]
pub mod one_pole;
#[path = "Osc.rs"]
pub mod osc;
#[path = "Reverb.rs"]
pub mod reverb;
#[path = "ReverbFast.rs"]
pub mod reverb_fast;
#[path = "WaveTableOsc.rs"]
pub mod wave_table_osc;

pub struct FMultichannelLinearResampler {
    frame: usize,
    fraction: f64,
    ratio: f64,
    target: f64,
    increment: f64,
    remaining: usize,
}

impl FMultichannelLinearResampler {
    /// Start on an integral source frame at the current source-to-device rate.
    pub fn new(frame: usize, ratio: f64) -> Self {
        Self {
            frame,
            fraction: 0.,
            ratio,
            target: ratio,
            increment: 0.,
            remaining: 0,
        }
    }

    /// Interpolate a pitch change across an explicit number of output frames.
    pub fn set_frame_ratio(&mut self, ratio: f64, frames: usize) {
        self.target = ratio;
        self.remaining = frames;
        if frames == 0 {
            self.ratio = ratio;
            self.increment = 0.;
        } else {
            self.increment = (ratio - self.ratio) / frames as f64;
        }
    }

    /// Return the source frame at the start of the next output interval.
    pub fn position(&self) -> usize {
        self.frame
    }

    /// Advance all channels in lockstep and interpolate across the loop seam.
    pub fn next<const N: usize>(&mut self, source: &[[f32; N]], looping: bool) -> Option<[f32; N]> {
        let a = source.get(self.frame)?;
        let b = source
            .get(self.frame + 1)
            .unwrap_or(if looping { &source[0] } else { a });
        let frame = std::array::from_fn(|i| a[i] + self.fraction as f32 * (b[i] - a[i]));
        self.fraction += self.ratio;
        let step = self.fraction as usize;
        self.fraction -= step as f64;
        self.frame += step;
        if looping && self.frame >= source.len() {
            self.frame %= source.len()
        }
        if self.remaining > 0 {
            self.remaining -= 1;
            self.ratio = if self.remaining == 0 {
                self.target
            } else {
                self.ratio + self.increment
            };
        }
        Some(frame)
    }
}

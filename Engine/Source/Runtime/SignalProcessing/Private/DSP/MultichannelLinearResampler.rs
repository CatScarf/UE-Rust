#[path = "AllPassFractionalDelay.rs"]
pub mod all_pass_fractional_delay;
#[path = "AudioBufferDistanceAttenuation.rs"]
pub mod audio_buffer_distance_attenuation;
#[path = "AudioLinearCurve.rs"]
pub mod audio_linear_curve;
#[path = "BiQuadFilter.rs"]
pub mod biquad;
#[path = "BufferOnePoleLPF.rs"]
pub mod buffer_one_pole_lpf;
#[path = "Delay.rs"]
pub mod delay;
#[path = "DelayStereo.rs"]
pub mod delay_stereo;
#[path = "Dsp.rs"]
pub mod dsp;
#[path = "DynamicsProcessor.rs"]
pub mod dynamics_processor;
#[path = "Envelope.rs"]
pub mod envelope;
#[path = "EnvelopeFollower.rs"]
pub mod envelope_follower;
#[path = "Filter.rs"]
pub mod filter;
#[path = "FloatArrayMath.rs"]
pub mod float_array_math;
#[path = "IntegerDelay.rs"]
pub mod integer_delay;
#[path = "InterpolatedOnePole.rs"]
pub mod interpolated_one_pole;
#[path = "ModulationMatrix.rs"]
pub mod modulation_matrix;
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

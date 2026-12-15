use crate::delay::FDelay;
use crate::dsp::{self, FLinearEase};
use crate::lfo::{ELFO, FLFO};

/// The three delay taps of the chorus effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EChorusDelays {
    Left,
    Center,
    Right,
}

const NUM_DELAY_TYPES: usize = 3;

/// A three-tap chorus effect with per-tap depth, feedback and modulation.
pub struct FChorus {
    delays: [FDelay; NUM_DELAY_TYPES],
    lfos: [FLFO; NUM_DELAY_TYPES],
    depth: [FLinearEase; NUM_DELAY_TYPES],
    feedback: [f32; NUM_DELAY_TYPES],
    min_delay_msec: f32,
    max_delay_msec: f32,
    delay_range_msec: f32,
    spread: f32,
    max_frequency_spread: f32,
    wet_level: f32,
    dry_level: f32,
    num_channels: usize,
}

impl Default for FChorus {
    /// Create a chorus with the UE default delay range and mix levels.
    fn default() -> Self {
        Self {
            delays: std::array::from_fn(|_| FDelay::new()),
            lfos: std::array::from_fn(|_| FLFO::new()),
            depth: std::array::from_fn(|_| FLinearEase::new()),
            feedback: [0.0; NUM_DELAY_TYPES],
            min_delay_msec: 5.0,
            max_delay_msec: 50.0,
            delay_range_msec: 45.0,
            spread: 0.0,
            max_frequency_spread: 10.0,
            wet_level: 0.5,
            dry_level: 0.5,
            num_channels: 0,
        }
    }
}

impl FChorus {
    /// Create a chorus with the UE default delay range and mix levels.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the delay lines, smoothing ramps and triangle LFOs.
    pub fn init(
        &mut self,
        sample_rate: f32,
        num_channels: usize,
        delay_length_sec: f32,
        control_sample_period: i32,
    ) -> Result<(), String> {
        let _ = control_sample_period;
        self.num_channels = num_channels;
        for index in 0..NUM_DELAY_TYPES {
            self.delays[index].init(sample_rate, delay_length_sec);
            self.depth[index].init(sample_rate);
            self.depth[index].set_value(0.5, 0.0);
            self.lfos[index].init(sample_rate, 0, None, 1)?;
            self.lfos[index].set_type(ELFO::Triangle);
            self.lfos[index].update();
            self.lfos[index].start();
        }
        Ok(())
    }

    /// Return the configured channel count.
    pub fn get_num_channels(&self) -> usize {
        self.num_channels
    }

    /// Set one tap's depth with a 20-second smoothing ramp.
    pub fn set_depth(&mut self, delay_type: EChorusDelays, depth: f32) {
        self.depth[delay_type as usize].set_value(dsp::clamp(depth, 0.0, 1.0), 20.0);
    }

    /// Set one tap's LFO frequency and refresh its phase increment.
    pub fn set_frequency(&mut self, delay_type: EChorusDelays, frequency: f32) {
        self.lfos[delay_type as usize].set_frequency(frequency);
        self.lfos[delay_type as usize].update();
    }

    /// Set one tap's feedback amount.
    pub fn set_feedback(&mut self, delay_type: EChorusDelays, feedback: f32) {
        self.feedback[delay_type as usize] = dsp::clamp(feedback, 0.0, 1.0);
    }

    /// Set the wet mix level.
    pub fn set_wet_level(&mut self, wet_level: f32) {
        self.wet_level = wet_level;
    }

    /// Set the dry mix level.
    pub fn set_dry_level(&mut self, dry_level: f32) {
        self.dry_level = dry_level;
    }

    /// Return the maximum supported chorus delay in milliseconds.
    pub fn get_max_delay_msec(&self) -> f32 {
        self.max_delay_msec
    }

    /// Set the left/right spread and update both LFO frequency offsets.
    pub fn set_spread(&mut self, spread: f32) {
        self.spread = dsp::clamp(spread, 0.0, 1.0);
        self.lfos[EChorusDelays::Left as usize]
            .set_frequency_mod(-self.spread * self.max_frequency_spread);
        self.lfos[EChorusDelays::Right as usize]
            .set_frequency_mod(self.spread * self.max_frequency_spread);
        self.lfos[EChorusDelays::Left as usize].update();
        self.lfos[EChorusDelays::Right as usize].update();
    }

    /// Process one interleaved frame through the chorus.
    pub fn process_audio_frame(&mut self, in_frame: &[f32], out_frame: &mut [f32]) {
        for index in 0..NUM_DELAY_TYPES {
            let mut quad_out = 0.0f32;
            let mut lfo_normal_phase_out = self.lfos[index].generate(Some(&mut quad_out));
            let lfo_quad_phase_out = quad_out;
            lfo_normal_phase_out = dsp::get_unipolar(lfo_normal_phase_out);
            let lfo_quad_phase_out2 = dsp::get_unipolar(-lfo_quad_phase_out);
            let quad_unipolar = dsp::get_unipolar(lfo_quad_phase_out);
            let depth_value = self.depth[index].get_next_value();
            if index == EChorusDelays::Left as usize {
                let _phase = quad_unipolar - self.spread;
                let new_delay =
                    quad_unipolar * depth_value * self.delay_range_msec + self.min_delay_msec;
                self.delays[index].set_delay_msec(new_delay);
            } else if index == EChorusDelays::Center as usize {
                let new_delay = lfo_normal_phase_out * depth_value * self.delay_range_msec
                    + self.min_delay_msec;
                self.delays[index].set_delay_msec(new_delay);
            } else {
                let new_delay =
                    lfo_quad_phase_out2 * depth_value * self.delay_range_msec + self.min_delay_msec;
                self.delays[index].set_delay_msec(new_delay);
            }
        }
        let mut delay_inputs = [0.0f32; NUM_DELAY_TYPES];
        if self.num_channels == 2 {
            delay_inputs[EChorusDelays::Left as usize] = in_frame[0];
            delay_inputs[EChorusDelays::Center as usize] = 0.5 * in_frame[0] + 0.5 * in_frame[1];
            delay_inputs[EChorusDelays::Right as usize] = in_frame[1];
        } else {
            delay_inputs[EChorusDelays::Left as usize] = in_frame[0];
            delay_inputs[EChorusDelays::Center as usize] = in_frame[0];
            delay_inputs[EChorusDelays::Right as usize] = in_frame[0];
        }
        let mut delay_outputs = [0.0f32; NUM_DELAY_TYPES];
        for index in 0..NUM_DELAY_TYPES {
            delay_outputs[index] = self.delays[index].read();
            self.delays[index].write_delay_and_inc(
                delay_inputs[index] + delay_outputs[index] * self.feedback[index],
            );
        }
        let center = delay_outputs[EChorusDelays::Center as usize];
        if self.num_channels == 2 {
            out_frame[0] = in_frame[0] * self.dry_level
                + self.wet_level * (delay_outputs[EChorusDelays::Left as usize] + 0.5 * center);
            out_frame[1] = in_frame[1] * self.dry_level
                + self.wet_level * (delay_outputs[EChorusDelays::Right as usize] + 0.5 * center);
        } else {
            out_frame[0] = in_frame[0] * self.dry_level
                + self.wet_level * (delay_outputs[EChorusDelays::Left as usize] + 0.5 * center);
            out_frame[0] += in_frame[0] * self.dry_level
                + self.wet_level * (delay_outputs[EChorusDelays::Right as usize] + 0.5 * center);
            out_frame[0] *= 0.5;
        }
    }

    /// Process an interleaved buffer through the chorus frame by frame.
    pub fn process_audio(&mut self, in_buffer: &[f32], num_samples: usize, out_buffer: &mut [f32]) {
        assert!(self.num_channels > 0, "Chorus has no channels");
        let mut sample_index = 0;
        while sample_index < num_samples {
            self.process_audio_frame(&in_buffer[sample_index..], &mut out_buffer[sample_index..]);
            sample_index += self.num_channels;
        }
    }
}

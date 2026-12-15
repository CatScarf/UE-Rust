use crate::circular_audio_buffer::TCircularAudioBuffer;
use crate::dsp;
use crate::param_interpolator::FParam;

/// Linear-interpolating pitch shifter that consumes an input block and produces resampled frames.
pub struct FLinearPitchShifter {
    previous_frame: Vec<f32>,
    pitch_shift_ratio: FParam,
    current_index: f32,
    num_channels: usize,
    interp_length_frames: i32,
    interp_frames_remaining: i32,
}

impl Default for FLinearPitchShifter {
    /// Create a two-channel pitch shifter at unity pitch.
    fn default() -> Self {
        let mut shifter = Self {
            previous_frame: Vec::new(),
            pitch_shift_ratio: FParam::new(),
            current_index: 0.0,
            num_channels: 0,
            interp_length_frames: 64,
            interp_frames_remaining: 0,
        };
        shifter.reset(2, 0.0, 64);
        shifter
    }
}

impl FLinearPitchShifter {
    /// Create a pitch shifter with the requested channel count.
    pub fn new(in_num_channels: i32) -> Self {
        let mut shifter = Self::default();
        shifter.reset(in_num_channels, 0.0, 64);
        shifter
    }

    /// Reset the pitch shifter history, pitch ratio and interpolation counters.
    pub fn reset(
        &mut self,
        in_num_channels: i32,
        in_initial_pitch_shift_semitones: f32,
        in_interp_length_frames: i32,
    ) {
        self.num_channels = in_num_channels.max(0) as usize;
        self.interp_length_frames = in_interp_length_frames;
        self.interp_frames_remaining = 0;
        self.pitch_shift_ratio
            .set_value(2.0f32.powf(in_initial_pitch_shift_semitones / 12.0), 0);
        self.previous_frame.clear();
        if self.num_channels > 0 {
            self.previous_frame.resize(self.num_channels, 0.0);
        }
        self.current_index = 0.0;
    }

    /// Resample one input block into the output circular buffer, returning rendered frames.
    pub fn process_audio(
        &mut self,
        input_buffer: &[f32],
        output_buffer: &TCircularAudioBuffer<f32>,
    ) -> i32 {
        if self.num_channels == 0 {
            return 0;
        }
        let num_input_frames = input_buffer.len() / self.num_channels;
        if num_input_frames == 0 {
            return 0;
        }
        let mut output_frames_rendered = 0i32;
        while self.current_index < 0.0 {
            let alpha = self.current_index + 1.0;
            for channel in 0..self.num_channels {
                let a = self.previous_frame.get(channel).copied().unwrap_or(0.0);
                let b = input_buffer.get(channel).copied().unwrap_or(0.0);
                output_buffer.push(a + (b - a) * alpha);
            }
            self.current_index += self.get_next_index_delta();
            output_frames_rendered += 1;
        }
        if self.interp_frames_remaining == 0
            && dsp::is_nearly_equal(1.0, self.pitch_shift_ratio.get_target())
        {
            output_buffer.push_slice(&input_buffer[..num_input_frames * self.num_channels]);
            return num_input_frames as i32 + output_frames_rendered;
        }
        let last_frame_index = num_input_frames as i32 - 1;
        let mut lower_frame_index = self.current_index.floor() as i32;
        let mut upper_frame_index = lower_frame_index + 1;
        while upper_frame_index < num_input_frames as i32 {
            let lower_sample_index = self.num_channels * lower_frame_index as usize;
            let upper_sample_index = self.num_channels * upper_frame_index as usize;
            let alpha = self.current_index - lower_frame_index as f32;
            for channel in 0..self.num_channels {
                let lower = input_buffer
                    .get(lower_sample_index + channel)
                    .copied()
                    .unwrap_or(0.0);
                let upper = input_buffer
                    .get(upper_sample_index + channel)
                    .copied()
                    .unwrap_or(0.0);
                output_buffer.push(lower + (upper - lower) * alpha);
            }
            output_frames_rendered += 1;
            self.current_index += self.get_next_index_delta();
            lower_frame_index = self.current_index.floor() as i32;
            upper_frame_index = lower_frame_index + 1;
        }
        self.current_index -= num_input_frames as f32;
        let final_sample_index = last_frame_index as usize * self.num_channels;
        for channel in 0..self.num_channels {
            if let Some(previous) = self.previous_frame.get_mut(channel) {
                *previous = input_buffer
                    .get(final_sample_index + channel)
                    .copied()
                    .unwrap_or(0.0);
            }
        }
        output_frames_rendered
    }

    /// Interpolate toward a new pitch shift in semitones.
    pub fn update_pitch_shift(&mut self, in_new_pitch_semitones: f32) {
        self.interp_frames_remaining = self.interp_length_frames;
        self.pitch_shift_ratio.set_value(
            2.0f32.powf(in_new_pitch_semitones / 12.0),
            self.interp_length_frames,
        );
        if dsp::is_nearly_equal(
            self.pitch_shift_ratio.get_value(),
            self.pitch_shift_ratio.get_target(),
        ) {
            self.interp_frames_remaining = 0;
        }
    }

    /// Return the next fractional index delta.
    fn get_next_index_delta(&mut self) -> f32 {
        if self.interp_frames_remaining != 0 {
            self.interp_frames_remaining -= 1;
            self.pitch_shift_ratio.update()
        } else {
            self.pitch_shift_ratio.get_target()
        }
    }
}

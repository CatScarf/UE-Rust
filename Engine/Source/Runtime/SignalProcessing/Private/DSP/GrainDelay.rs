use crate::delay::FDelay;
use crate::dynamics_processor::{EDynamicsProcessingMode, FDynamicsProcessor};
use crate::envelope_follower::EPeakMode;
use crate::grain_envelope;
use crate::tap_delay_pitch_shifter::FTapDelayPitchShifter;

const GRAIN_ENVELOPE_SAMPLE_COUNT: i32 = 1024;
const MAX_ABS_PITCH_SHIFT_IN_OCTAVES: f32 = 6.0;

/// Per-grain tap delay and pitch shift state.
struct FGrain {
    delay_tap_position_milliseconds: f32,
    num_frames_rendered: f32,
    duration_frames: f32,
    pitch_shift_ratio_offset: f32,
    pitch_shifter: FTapDelayPitchShifter,
}

impl Default for FGrain {
    /// Create an idle grain with a self-contained pitch shifter.
    fn default() -> Self {
        Self {
            delay_tap_position_milliseconds: 0.0,
            num_frames_rendered: 0.0,
            duration_frames: 0.0,
            pitch_shift_ratio_offset: 1.0,
            pitch_shifter: FTapDelayPitchShifter::new(),
        }
    }
}

impl FGrain {
    /// Configure the grain pitch shifter from the base ratio and duration.
    fn set_grain_pitch_shift_ratio(&mut self, in_pitch_shift_ratio_base: f32, in_sample_rate: f32) {
        if in_sample_rate <= 0.0 {
            return;
        }
        let duration_milliseconds = 1000.0 * self.duration_frames / in_sample_rate;
        self.pitch_shifter.set_delay_length(duration_milliseconds);
        self.pitch_shifter
            .set_pitch_shift_ratio(in_pitch_shift_ratio_base * self.pitch_shift_ratio_offset);
    }
}

/// Granular delay with feedback, pitch shifting and envelope shaping.
pub struct FGrainDelay {
    free_grains: Vec<usize>,
    active_grains: Vec<usize>,
    grain_pool: Vec<FGrain>,
    grain_envelope: grain_envelope::grain::FEnvelope,
    grain_envelope_type: grain_envelope::grain::EEnvelope,
    grain_delay_line: FDelay,
    feedback_amount: f32,
    last_frame: f32,
    dynamics_processor: FDynamicsProcessor,
    max_grains: i32,
    sample_rate: f32,
    pitch_shift_ratio_base: f32,
    max_delay_seconds: f32,
}

impl FGrainDelay {
    /// Create a grain delay for the requested sample rate and maximum delay.
    pub fn new(in_sample_rate: f32, in_max_delay_seconds: f32) -> Self {
        let max_delay_seconds = in_max_delay_seconds.max(0.0);
        let rounding_error_buffer_in_seconds = if in_sample_rate > 0.0 {
            1.0 / in_sample_rate
        } else {
            0.0
        };
        let max_tap_delay_in_seconds = (FTapDelayPitchShifter::MAX_DELAY_LENGTH + 1.0) / 1000.0;
        let delay_line_size_in_seconds =
            max_delay_seconds + max_tap_delay_in_seconds + rounding_error_buffer_in_seconds;
        let mut grain_delay_line = FDelay::new();
        grain_delay_line.init(in_sample_rate, delay_line_size_in_seconds);
        let mut grain_envelope = Vec::new();
        grain_envelope::grain::generate_envelope_data(
            &mut grain_envelope,
            GRAIN_ENVELOPE_SAMPLE_COUNT,
            grain_envelope::grain::EEnvelope::Gaussian,
        );
        let mut delay = Self {
            free_grains: Vec::new(),
            active_grains: Vec::new(),
            grain_pool: Vec::new(),
            grain_envelope,
            grain_envelope_type: grain_envelope::grain::EEnvelope::Gaussian,
            grain_delay_line,
            feedback_amount: 0.0,
            last_frame: 0.0,
            dynamics_processor: FDynamicsProcessor::new(),
            max_grains: 16,
            sample_rate: in_sample_rate,
            pitch_shift_ratio_base: 1.0,
            max_delay_seconds,
        };
        delay.init_dynamics_processor();
        delay
    }

    /// Reset the delay line, dynamics processor and all active grains.
    pub fn reset(&mut self) {
        self.grain_delay_line.reset();
        self.init_dynamics_processor();
        let mut active_grains = std::mem::take(&mut self.active_grains);
        self.free_grains.append(&mut active_grains);
    }

    /// Clamp a grain tap delay to the configured maximum.
    pub fn get_grain_delay_clamped(&self, in_delay: f32) -> f32 {
        in_delay.clamp(0.0, 1000.0 * self.max_delay_seconds)
    }

    /// Clamp a grain duration to the configured maximum.
    pub fn get_grain_duration_clamped(&self, in_duration: f32) -> f32 {
        in_duration.clamp(0.0, 1000.0 * self.max_delay_seconds)
    }

    /// Clamp a normalized grain delay ratio.
    pub fn get_grain_delay_ratio_clamped(&self, in_grain_delay_ratio: f32) -> f32 {
        in_grain_delay_ratio.clamp(-1.0, 1.0)
    }

    /// Clamp a grain pitch shift in semitones.
    pub fn get_grain_pitch_shift_clamped(&self, in_pitch_shift: f32) -> f32 {
        let max_shift = 12.0 * MAX_ABS_PITCH_SHIFT_IN_OCTAVES;
        in_pitch_shift.clamp(-max_shift, max_shift)
    }

    /// Convert a pitch shift in semitones to a frame ratio.
    pub fn get_grain_pitch_shift_frame_ratio(&self, in_pitch_shift: f32) -> f32 {
        2.0f32.powf(in_pitch_shift / 12.0)
    }

    /// Set the maximum number of simultaneously active grains.
    pub fn set_max_grains(&mut self, in_max_grains: i32) {
        self.max_grains = in_max_grains.clamp(1, 100);
    }

    /// Select the grain envelope shape.
    pub fn set_grain_envelope(&mut self, in_grain_envelope: grain_envelope::grain::EEnvelope) {
        if self.grain_envelope_type != in_grain_envelope {
            self.grain_envelope_type = in_grain_envelope;
            grain_envelope::grain::generate_envelope_data(
                &mut self.grain_envelope,
                GRAIN_ENVELOPE_SAMPLE_COUNT,
                self.grain_envelope_type,
            );
        }
    }

    /// Set the output feedback amount feeding the delay input.
    pub fn set_feedback_amount(&mut self, in_feedback_amount: f32) {
        self.feedback_amount = in_feedback_amount.clamp(0.0, 0.95);
    }

    /// Set the base pitch shift ratio shared by all grains.
    pub fn set_grain_base_pitch_shift_ratio(&mut self, in_pitch_ratio_base: f32) {
        if !crate::dsp::is_nearly_equal(in_pitch_ratio_base, self.pitch_shift_ratio_base) {
            self.pitch_shift_ratio_base = in_pitch_ratio_base;
            let active_grains = self.active_grains.clone();
            for grain_id in active_grains {
                if let Some(grain) = self.grain_pool.get_mut(grain_id) {
                    grain.set_grain_pitch_shift_ratio(in_pitch_ratio_base, self.sample_rate);
                }
            }
        }
    }

    /// Spawn one grain with a tap delay, duration and pitch offset.
    pub fn spawn_grain(
        &mut self,
        in_delay: f32,
        in_duration: f32,
        in_pitch_shift_ratio_offset: f32,
    ) {
        if self.active_grains.len() >= self.max_grains.max(1) as usize {
            return;
        }
        let new_grain_id = if let Some(free_id) = self.free_grains.pop() {
            free_id
        } else {
            self.grain_pool.push(FGrain::default());
            self.grain_pool.len() - 1
        };
        let duration_seconds = 0.001 * in_duration;
        if let Some(new_grain) = self.grain_pool.get_mut(new_grain_id) {
            new_grain.num_frames_rendered = 0.0;
            new_grain.delay_tap_position_milliseconds = in_delay;
            new_grain.duration_frames = (duration_seconds * self.sample_rate).max(1.0);
            new_grain.pitch_shift_ratio_offset = in_pitch_shift_ratio_offset;
            new_grain
                .pitch_shifter
                .init(self.sample_rate, 0.0, 1000.0 * duration_seconds);
            new_grain.set_grain_pitch_shift_ratio(self.pitch_shift_ratio_base, self.sample_rate);
        }
        self.active_grains.push(new_grain_id);
    }

    /// Render one output frame from all active grains and run the limiter.
    fn synthesize_frame(
        free_grains: &mut Vec<usize>,
        active_grains: &mut Vec<usize>,
        grain_pool: &mut [FGrain],
        grain_envelope: &[f32],
        dynamics_processor: &mut FDynamicsProcessor,
        in_delay_line: &FDelay,
    ) -> f32 {
        let mut out_frame = 0.0f32;
        let mut active_index = active_grains.len();
        while active_index > 0 {
            active_index -= 1;
            let Some(&grain_id) = active_grains.get(active_index) else {
                continue;
            };
            let Some(grain) = grain_pool.get_mut(grain_id) else {
                continue;
            };
            if grain.duration_frames == 0.0 {
                continue;
            }
            let fraction = (grain.num_frames_rendered / grain.duration_frames).min(1.0);
            let grain_volume = grain_envelope::grain::get_value(grain_envelope, fraction);
            let shifted_sample = grain.pitch_shifter.read_doppler_shifted_tap_from_delay(
                in_delay_line,
                grain.delay_tap_position_milliseconds,
            );
            out_frame += grain_volume * shifted_sample;
            grain.num_frames_rendered += 1.0;
            if grain.num_frames_rendered >= grain.duration_frames {
                free_grains.push(grain_id);
                active_grains.swap_remove(active_index);
            }
        }
        let in_frame = [out_frame];
        let mut processed_frame = [0.0f32];
        dynamics_processor.process_audio(&in_frame, &mut processed_frame, None, None);
        processed_frame[0]
    }

    /// Synthesize output frames from the delay line while feeding input and feedback.
    pub fn synthesize_audio(
        &mut self,
        start_frame: i32,
        end_frame: i32,
        in_audio_buffer: &[f32],
        out_audio_buffer: &mut [f32],
    ) {
        if start_frame < 0 || end_frame < start_frame {
            return;
        }
        let start = start_frame as usize;
        let end = (end_frame as usize)
            .min(in_audio_buffer.len().saturating_sub(1))
            .min(out_audio_buffer.len().saturating_sub(1));
        if start > end || start >= in_audio_buffer.len() || start >= out_audio_buffer.len() {
            return;
        }
        let Self {
            grain_delay_line,
            feedback_amount,
            last_frame,
            free_grains,
            active_grains,
            grain_pool,
            grain_envelope,
            dynamics_processor,
            ..
        } = self;
        for (in_sample, out_sample) in in_audio_buffer[start..=end]
            .iter()
            .zip(out_audio_buffer[start..=end].iter_mut())
        {
            grain_delay_line.write_delay_and_inc(*in_sample + *feedback_amount * *last_frame);
            *last_frame = Self::synthesize_frame(
                free_grains,
                active_grains,
                grain_pool,
                grain_envelope,
                dynamics_processor,
                grain_delay_line,
            );
            *out_sample = *last_frame;
        }
    }

    /// Configure the grain limiter dynamics processor.
    fn init_dynamics_processor(&mut self) {
        self.dynamics_processor.init(self.sample_rate, 1);
        self.dynamics_processor.set_lookahead_msec(3.0);
        self.dynamics_processor.set_attack_time(0.0);
        self.dynamics_processor.set_release_time(10.0);
        self.dynamics_processor.set_threshold(-6.0);
        self.dynamics_processor.set_knee_bandwidth(3.0);
        self.dynamics_processor.set_input_gain(0.0);
        self.dynamics_processor.set_output_gain(0.0);
        self.dynamics_processor.set_analog_mode(false);
        self.dynamics_processor.set_peak_mode(EPeakMode::Peak);
        self.dynamics_processor
            .set_processing_mode(EDynamicsProcessingMode::Limiter);
    }
}

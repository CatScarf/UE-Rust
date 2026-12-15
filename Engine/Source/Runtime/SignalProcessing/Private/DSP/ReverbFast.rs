use crate::early_reflections_fast::{FEarlyReflectionsFast, FEarlyReflectionsFastSettings};
use crate::float_array_math;
use crate::late_reflections_fast::{FLateReflectionsFast, FLateReflectionsFastSettings};

/// How late-reflections reverb maps to quad output channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EQuadBehavior {
    StereoOnly,
    QuadMatched,
    QuadFlipped,
}

/// Settings for the fast plate reverb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FPlateReverbFastSettings {
    pub early_reflections: FEarlyReflectionsFastSettings,
    pub late_reflections: FLateReflectionsFastSettings,
    pub b_enable_early_reflections: bool,
    pub b_enable_late_reflections: bool,
    pub quad_behavior: EQuadBehavior,
}

impl Default for FPlateReverbFastSettings {
    /// Create settings with both reflection stages enabled in stereo.
    fn default() -> Self {
        Self {
            early_reflections: FEarlyReflectionsFastSettings::default(),
            late_reflections: FLateReflectionsFastSettings::default(),
            b_enable_early_reflections: true,
            b_enable_late_reflections: true,
            quad_behavior: EQuadBehavior::StereoOnly,
        }
    }
}

/// A plate reverb combining early and late reflection processors.
pub struct FPlateReverbFast {
    settings: FPlateReverbFastSettings,
    early_reflections: FEarlyReflectionsFast,
    late_reflections: FLateReflectionsFast,
}

impl FPlateReverbFast {
    /// Create the fast plate reverb and apply its initial settings.
    pub fn new(
        sample_rate: f32,
        max_internal_buffer_samples: i32,
        settings: &FPlateReverbFastSettings,
    ) -> Self {
        let early_reflections = FEarlyReflectionsFast::new(
            sample_rate,
            max_internal_buffer_samples,
            &FEarlyReflectionsFastSettings::default(),
        );
        let late_reflections = FLateReflectionsFast::new(
            sample_rate,
            max_internal_buffer_samples,
            &settings.late_reflections,
        );
        let mut reverb = Self {
            settings: FPlateReverbFastSettings::default(),
            early_reflections,
            late_reflections,
        };
        reverb.set_settings(settings);
        reverb
    }

    /// Copy and apply new settings, flushing disabled stages.
    pub fn set_settings(&mut self, settings: &FPlateReverbFastSettings) {
        if self.settings.b_enable_early_reflections && !settings.b_enable_early_reflections {
            self.early_reflections.flush_audio();
        }
        if self.settings.b_enable_late_reflections && !settings.b_enable_late_reflections {
            self.late_reflections.flush_audio();
        }
        self.settings = *settings;
        self.apply_settings();
    }

    /// Return the current settings.
    pub fn get_settings(&self) -> &FPlateReverbFastSettings {
        &self.settings
    }

    /// Clamp settings for both reflection stages.
    pub fn clamp_settings(settings: &mut FPlateReverbFastSettings) {
        FLateReflectionsFast::clamp_settings(&mut settings.late_reflections);
        FEarlyReflectionsFast::clamp_settings(&mut settings.early_reflections);
    }

    /// Clear all reverb audio history.
    pub fn flush_audio(&mut self) {
        self.early_reflections.flush_audio();
        self.late_reflections.flush_audio();
    }

    /// Apply the current settings to both reflection stages.
    fn apply_settings(&mut self) {
        self.early_reflections
            .set_settings(&self.settings.early_reflections);
        self.late_reflections
            .set_settings(&self.settings.late_reflections);
    }

    /// Process interleaved input into an interleaved reverberated output.
    pub fn process_audio(
        &mut self,
        in_samples: &[f32],
        in_num_channels: usize,
        out_samples: &mut Vec<f32>,
        out_num_channels: usize,
    ) {
        if in_samples.is_empty() {
            out_samples.clear();
            return;
        }
        assert!(
            in_num_channels == 1 || in_num_channels == 2,
            "Plate reverb only supports one or two channel input"
        );
        assert!(
            out_num_channels >= 2,
            "Plate reverb requires at least two output channels"
        );
        let in_num = in_samples.len();
        let in_num_frames = in_num / in_num_channels;
        if in_num == 0 {
            out_samples.clear();
            return;
        }
        if !self.settings.b_enable_early_reflections && !self.settings.b_enable_late_reflections {
            let out_num = in_num_frames * out_num_channels;
            out_samples.clear();
            out_samples.resize(out_num, 0.0);
            return;
        }
        let mut front_left_reverb = vec![0.0f32; in_num_frames];
        let mut front_right_reverb = vec![0.0f32; in_num_frames];
        if self.settings.b_enable_early_reflections && !self.settings.b_enable_late_reflections {
            self.early_reflections.process_audio(
                in_samples,
                in_num_channels,
                &mut front_left_reverb,
                &mut front_right_reverb,
            );
        } else if !self.settings.b_enable_early_reflections
            && self.settings.b_enable_late_reflections
        {
            self.late_reflections.process_audio(
                in_samples,
                in_num_channels,
                &mut front_left_reverb,
                &mut front_right_reverb,
            );
        } else if self.settings.b_enable_early_reflections
            && self.settings.b_enable_late_reflections
        {
            let mut front_left_late = vec![0.0f32; in_num_frames];
            let mut front_right_late = vec![0.0f32; in_num_frames];
            let mut front_left_early = vec![0.0f32; in_num_frames];
            let mut front_right_early = vec![0.0f32; in_num_frames];
            self.early_reflections.process_audio(
                in_samples,
                in_num_channels,
                &mut front_left_early,
                &mut front_right_early,
            );
            self.late_reflections.process_audio(
                in_samples,
                in_num_channels,
                &mut front_left_late,
                &mut front_right_late,
            );
            float_array_math::array_sum(
                &front_left_early,
                &front_left_late,
                &mut front_left_reverb,
            );
            float_array_math::array_sum(
                &front_right_early,
                &front_right_late,
                &mut front_right_reverb,
            );
        }
        self.interleave_and_mix_output(
            &front_left_reverb,
            &front_right_reverb,
            out_samples,
            out_num_channels,
        );
    }

    /// Interleave stereo reverb outputs with optional quad mapping.
    fn interleave_and_mix_output(
        &self,
        front_left_samples: &[f32],
        front_right_samples: &[f32],
        out_samples: &mut Vec<f32>,
        out_num_channels: usize,
    ) {
        let in_num_frames = front_left_samples.len();
        let out_num = out_num_channels * in_num_frames;
        out_samples.clear();
        out_samples.resize(out_num, 0.0);
        if out_num_channels == 2 {
            for frame in 0..in_num_frames {
                out_samples[frame * 2] = front_left_samples[frame];
                out_samples[frame * 2 + 1] = front_right_samples[frame];
            }
            return;
        }
        if out_num_channels < 5 || self.settings.quad_behavior == EQuadBehavior::StereoOnly {
            for frame in 0..in_num_frames {
                out_samples[frame * out_num_channels] = front_left_samples[frame];
                out_samples[frame * out_num_channels + 1] = front_right_samples[frame];
            }
            return;
        }
        let left_attenuated: Vec<f32> =
            front_left_samples.iter().map(|value| 0.5 * value).collect();
        let right_attenuated: Vec<f32> = front_right_samples
            .iter()
            .map(|value| 0.5 * value)
            .collect();
        let (back_left, back_right) = if self.settings.quad_behavior == EQuadBehavior::QuadFlipped {
            (&right_attenuated, &left_attenuated)
        } else {
            (&left_attenuated, &right_attenuated)
        };
        for frame in 0..in_num_frames {
            let out_pos = frame * out_num_channels;
            out_samples[out_pos] = left_attenuated[frame];
            out_samples[out_pos + 1] = right_attenuated[frame];
            out_samples[out_pos + 4] = back_left[frame];
            out_samples[out_pos + 5] = back_right[frame];
        }
    }
}

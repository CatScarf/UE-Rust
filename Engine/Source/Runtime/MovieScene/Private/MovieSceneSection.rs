use crate::movie_scene_channel::FFrameNumber;
use crate::movie_scene_channel_proxy::FMovieSceneChannelProxy;
use crate::movie_scene_signed_object::UMovieSceneSignedObject;
use crate::movie_scene_time_helpers::FMovieSceneFrameRange;

/// Section completion state restoration policy matching UE 6 EMovieSceneCompletionMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMovieSceneCompletionMode {
    KeepState = 0,
    RestoreState = 1,
    #[default]
    ProjectDefault = 2,
}

/// Section blend mode matching UE 6 EMovieSceneBlendType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMovieSceneBlendType {
    #[default]
    Absolute = 1,
    Additive = 2,
    Relative = 4,
    AdditiveFromBase = 8,
}

/// Ease-in / ease-out settings matching UE 6 FMovieSceneEasingSettings.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FMovieSceneEasingSettings {
    pub auto_ease_in_duration: i32,
    pub auto_ease_out_duration: i32,
    pub manual_ease_in_duration: i32,
    pub manual_ease_out_duration: i32,
    pub manual_ease_in: bool,
    pub manual_ease_out: bool,
}

impl FMovieSceneEasingSettings {
    /// Return effective ease-in duration in frames.
    pub fn get_ease_in_duration(&self) -> i32 {
        if self.manual_ease_in {
            self.manual_ease_in_duration
        } else {
            self.auto_ease_in_duration
        }
    }

    /// Return effective ease-out duration in frames.
    pub fn get_ease_out_duration(&self) -> i32 {
        if self.manual_ease_out {
            self.manual_ease_out_duration
        } else {
            self.auto_ease_out_duration
        }
    }
}

/// Base timeline section spanning a frame range matching UE 6 UMovieSceneSection.
#[derive(Debug, Clone, PartialEq)]
pub struct UMovieSceneSection {
    pub base: UMovieSceneSignedObject,
    pub section_range: FMovieSceneFrameRange,
    pub pre_roll_frames: FFrameNumber,
    pub post_roll_frames: FFrameNumber,
    pub row_index: i32,
    pub overlap_priority: i32,
    pub is_active: bool,
    pub is_locked: bool,
    pub completion_mode: EMovieSceneCompletionMode,
    pub blend_type: EMovieSceneBlendType,
    pub easing: FMovieSceneEasingSettings,
    pub channel_proxy: FMovieSceneChannelProxy,
}

impl Default for UMovieSceneSection {
    /// Initialize an active unlocked section matching UE 6 defaults.
    fn default() -> Self {
        Self {
            base: UMovieSceneSignedObject::default(),
            section_range: FMovieSceneFrameRange::infinite(),
            pre_roll_frames: FFrameNumber(0),
            post_roll_frames: FFrameNumber(0),
            row_index: 0,
            overlap_priority: 0,
            is_active: true,
            is_locked: false,
            completion_mode: EMovieSceneCompletionMode::ProjectDefault,
            blend_type: EMovieSceneBlendType::Absolute,
            easing: FMovieSceneEasingSettings::default(),
            channel_proxy: FMovieSceneChannelProxy::default(),
        }
    }
}

impl UMovieSceneSection {
    /// Evaluate normalized ease weight in `[0, 1]` at `frame`.
    pub fn evaluate_easing(&self, frame: FFrameNumber) -> f32 {
        if !self.section_range.has_lower || !self.section_range.has_upper {
            return 1.0;
        }
        let mut weight = 1.0_f32;
        let ease_in = self.easing.get_ease_in_duration();
        if ease_in > 0 {
            let rel = frame.0 - self.section_range.lower.0;
            if rel < ease_in {
                weight *= (rel.max(0) as f32 / ease_in as f32).clamp(0.0, 1.0);
            }
        }
        let ease_out = self.easing.get_ease_out_duration();
        if ease_out > 0 {
            let rel = self.section_range.upper.0 - frame.0;
            if rel < ease_out {
                weight *= (rel.max(0) as f32 / ease_out as f32).clamp(0.0, 1.0);
            }
        }
        weight
    }
}

use crate::movie_scene_channel::FFrameNumber;
use crate::movie_scene_time_warp_variant::FMovieSceneTimeWarpVariant;

/// Sub-sequence timing/looping parameters matching UE 6 FMovieSceneSectionTimingParametersFrames.
#[derive(Debug, Clone, PartialEq)]
pub struct FMovieSceneSectionTimingParametersFrames {
    pub play_rate: FMovieSceneTimeWarpVariant,
    pub inner_start_offset: FFrameNumber,
    pub inner_end_offset: FFrameNumber,
    pub first_loop_start_frame_offset: FFrameNumber,
    pub loop_enabled: bool,
    pub clamp: bool,
    pub reverse: bool,
}

impl Default for FMovieSceneSectionTimingParametersFrames {
    /// Initialize unit play rate timing parameters.
    fn default() -> Self {
        Self {
            play_rate: FMovieSceneTimeWarpVariant::FixedPlayRate(1.0),
            inner_start_offset: FFrameNumber(0),
            inner_end_offset: FFrameNumber(0),
            first_loop_start_frame_offset: FFrameNumber(0),
            loop_enabled: false,
            clamp: false,
            reverse: false,
        }
    }
}

impl FMovieSceneSectionTimingParametersFrames {
    /// Transform outer frame time into inner sub-sequence frame time given `inner_duration`.
    pub fn transform_outer_to_inner(&self, outer_offset: f64, inner_duration: f64) -> f64 {
        let mut t =
            self.play_rate.evaluate(outer_offset) + self.first_loop_start_frame_offset.0 as f64;
        if self.reverse {
            t = inner_duration - t;
        }
        if self.loop_enabled && inner_duration > 0.0 {
            t = t.rem_euclid(inner_duration);
        } else if self.clamp && inner_duration > 0.0 {
            t = t.clamp(0.0, inner_duration);
        }
        t + self.inner_start_offset.0 as f64
    }
}

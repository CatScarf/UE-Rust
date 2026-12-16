use crate::movie_scene_channel::{FFrameNumber, FFrameRate, FFrameTime, FMovieSceneChannel};
use crate::movie_scene_channel_data::FMovieSceneChannelData;
use crate::movie_scene_curve_channel_common::ERichCurveInterpMode;
use crate::movie_scene_curve_channel_impl::evaluate_curve_segment;

/// Domain interpretation for time warp curves matching UE 6 ETimeWarpChannelDomain.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ETimeWarpChannelDomain {
    #[default]
    Time = 0,
    PlayRate = 1,
}

/// Time warp curve channel supporting time/play-rate domains and inverse dilation matching UE 6 FMovieSceneTimeWarpChannel.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneTimeWarpChannel {
    pub domain: ETimeWarpChannelDomain,
    pub data: FMovieSceneChannelData<f64>,
    pub default_value: f64,
    pub has_default_value: bool,
}

impl FMovieSceneTimeWarpChannel {
    /// Evaluate warped time or play rate at `in_time`.
    pub fn evaluate(&self, in_time: FFrameTime) -> Option<f64> {
        let n = self.data.times.len();
        if n == 0 {
            return self.has_default_value.then_some(self.default_value);
        }
        let t = in_time.as_decimal();
        let idx = self.data.times.partition_point(|k| (k.0 as f64) <= t);
        if idx == 0 {
            return Some(self.data.values[0]);
        }
        if idx >= n {
            return Some(self.data.values[n - 1]);
        }
        Some(evaluate_curve_segment(
            self.data.times[idx - 1].0 as f64,
            self.data.values[idx - 1],
            0.0,
            self.data.times[idx].0 as f64,
            self.data.values[idx],
            0.0,
            ERichCurveInterpMode::Linear,
            t,
        ))
    }

    /// Dilate key times and inversely scale PlayRate values matching UE 6 Dilate(FMovieSceneTimeWarpChannel*).
    pub fn dilate(&mut self, origin: FFrameNumber, dilation_factor: f64) {
        if dilation_factor.abs() <= 1e-9 {
            return;
        }
        if self.domain == ETimeWarpChannelDomain::PlayRate {
            for val in &mut self.data.values {
                *val /= dilation_factor;
            }
        }
        self.data.dilate(origin, dilation_factor);
    }
}

impl FMovieSceneChannel for FMovieSceneTimeWarpChannel {
    /// Return number of time-warp keys.
    fn get_num_keys(&self) -> usize {
        self.data.times.len()
    }

    /// Clear keys and default value.
    fn reset(&mut self) {
        self.data = FMovieSceneChannelData::default();
        self.has_default_value = false;
    }

    /// Offset key times.
    fn offset(&mut self, delta_position: FFrameNumber) {
        self.data.offset(delta_position);
    }

    /// Rescale key times between tick rates.
    fn change_frame_resolution(&mut self, source_rate: FFrameRate, dest_rate: FFrameRate) {
        self.data.change_frame_resolution(source_rate, dest_rate);
    }

    /// Borrow sorted key times slice.
    fn get_key_times(&self) -> &[FFrameNumber] {
        &self.data.times
    }
}

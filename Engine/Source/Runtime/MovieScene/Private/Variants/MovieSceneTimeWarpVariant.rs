use crate::movie_scene_time_warp_variant_payloads;

/// Discriminated time-warp operation matching UE 6 FMovieSceneTimeWarpVariant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FMovieSceneTimeWarpVariant {
    FixedPlayRate(f64),
    FixedTime(movie_scene_time_warp_variant_payloads::FMovieSceneTimeWarpFixedFrame),
    FrameRate(movie_scene_time_warp_variant_payloads::FMovieSceneTimeWarpFrameRate),
    Loop(movie_scene_time_warp_variant_payloads::FMovieSceneTimeWarpLoop),
    Clamp(movie_scene_time_warp_variant_payloads::FMovieSceneTimeWarpClamp),
    LoopFloat(movie_scene_time_warp_variant_payloads::FMovieSceneTimeWarpLoopFloat),
    ClampFloat(movie_scene_time_warp_variant_payloads::FMovieSceneTimeWarpClampFloat),
}

impl Default for FMovieSceneTimeWarpVariant {
    /// Default time warp is unit play rate (`1.0`).
    fn default() -> Self {
        Self::FixedPlayRate(1.0)
    }
}

impl FMovieSceneTimeWarpVariant {
    /// Construct from literal play rate, collapsing near-zero rates to FixedTime(0) matching UE 6 Set(double).
    pub fn from_play_rate(play_rate: f64) -> Self {
        if play_rate.abs() <= 1e-8 {
            Self::FixedTime(
                movie_scene_time_warp_variant_payloads::FMovieSceneTimeWarpFixedFrame::default(),
            )
        } else {
            Self::FixedPlayRate(play_rate)
        }
    }

    /// Evaluate warped tick coordinate for `in_time`.
    pub fn evaluate(&self, in_time: f64) -> f64 {
        match *self {
            Self::FixedPlayRate(rate) => in_time * rate,
            Self::FixedTime(f) => f.frame_number.0 as f64,
            Self::FrameRate(r) => {
                if r.frame_rate.numerator > 0 && r.frame_rate.denominator > 0 {
                    let step = r.frame_rate.denominator as f64 / r.frame_rate.numerator as f64;
                    (in_time / step).floor() * step
                } else {
                    in_time
                }
            }
            Self::Loop(l) => {
                let dur = l.duration.0 as f64;
                if dur > 0.0 {
                    in_time.rem_euclid(dur)
                } else {
                    0.0
                }
            }
            Self::Clamp(c) => in_time.clamp(0.0, c.max.0 as f64),
            Self::LoopFloat(l) => {
                let dur = l.duration as f64;
                if dur > 0.0 {
                    in_time.rem_euclid(dur)
                } else {
                    0.0
                }
            }
            Self::ClampFloat(c) => in_time.clamp(0.0, c.max as f64),
        }
    }
}
